use crate::prelude::*;
use css_ast::{Rule, SelectorComponent, StyleRule, StyleSheet, VisitMut};
use css_lexer::Token;
use css_parse::{CursorCompactWriteSink, OutputTrivia, SemanticEq, SourceCursor, SourceCursorSink, T, Tokens, Vec};

/// Combines adjacent top-level class rules with the same compacted declarations.
pub struct MergeAdjacentRules<'a, 'ctx, N: NodeWithMetadata<CssMetadata>> {
	transformer: &'ctx Transformer<'a, CssMetadata, N, CssMinifierFeature>,
}

impl<'a, 'ctx, N> Transform<'a, 'ctx, CssMetadata, N, CssMinifierFeature> for MergeAdjacentRules<'a, 'ctx, N>
where
	N: NodeWithMetadata<CssMetadata>,
{
	fn skips_subtree(metadata: &CssMetadata) -> bool {
		!metadata.has_style_rules()
	}

	fn new(transformer: &'ctx Transformer<'a, CssMetadata, N, CssMinifierFeature>) -> Self {
		Self { transformer }
	}
}

fn mergeable(style: &StyleRule) -> bool {
	let [(selector, None)] = &style.rule.prelude.0[..] else { return false };
	let [SelectorComponent::Class(class)] = &selector.0[..] else { return false };
	let block = &style.rule.block;
	// A CSS 2.1 parser rejects a list containing a class starting with two hyphens.
	// The lexer also marks escaped spellings that compact to this prefix.
	!Token::from(class.name).is_dashed_ident()
		&& !block.close_curly.to_span().is_empty()
		&& block.rules.is_empty()
		&& !block.declarations.is_empty()
}

// Value equality must preserve case-sensitive identifiers and token separators that
// SemanticEq ignores. Keep borrowed cursors, never a serialized copy of the block.
struct BlockTokens<'a, 's>(Vec<'a, SourceCursor<'s>>);

impl<'s> BlockTokens<'_, 's> {
	fn collect(&mut self, style: &StyleRule, source: &'s str, tokens: &Tokens, trivia: &mut OutputTrivia) {
		self.0.clear();
		let block = &style.rule.block;
		// Check both modes: ParserReturn::with_trivia can also be applied to the transformed tree.
		block.to_cursors(&mut CursorCompactWriteSink::with_source(source, &mut *self));
		trivia.write(tokens, block, &mut CursorCompactWriteSink::with_source(source, self));
	}
}

impl<'s> SourceCursorSink<'s> for BlockTokens<'_, 's> {
	fn append(&mut self, cursor: SourceCursor<'s>) {
		self.0.push(cursor);
	}
}

impl PartialEq for BlockTokens<'_, '_> {
	fn eq(&self, other: &Self) -> bool {
		self.0.len() == other.0.len() && self.0.iter().zip(&other.0).all(|(a, b)| a.eq_compact(b))
	}
}

fn same_declaration_shape<'a>(a: &StyleRule<'a>, b: &StyleRule<'a>, text: &str) -> bool {
	let a = &a.rule.block.declarations;
	let b = &b.rule.block.declarations;
	a.len() == b.len()
		&& a.iter().zip(b).all(|(a, b)| {
			a.name.semantic_eq(&b.name, text)
				&& a.important.semantic_eq(&b.important, text)
				&& std::mem::discriminant(&a.value) == std::mem::discriminant(&b.value)
		})
}

#[visitor]
impl<'a, 'ctx, N> VisitMut<'a> for MergeAdjacentRules<'a, 'ctx, N>
where
	N: NodeWithMetadata<CssMetadata>,
{
	fn visit_style_sheet(&mut self, _: &mut StyleSheet<'a>) -> VisitFlow {
		VisitFlow::SKIP_CHILDREN
	}

	fn exit_style_sheet(&mut self, sheet: &mut StyleSheet<'a>) {
		if sheet.rules.len() < 2 {
			return;
		}

		// Decide before editing so we borrow the transformed text once and never revisit a growing selector list.
		let text = self.transformer.text();
		let source: &str = &text;
		let alloc = self.transformer.alloc();
		let mut previous = BlockTokens(Vec::new_in(alloc));
		let mut current = BlockTokens(Vec::new_in(alloc));
		let tokens = self.transformer.tokens();
		let mut trivia = self.transformer.trivia.with_trivia();
		let mut joins = Vec::new_in(alloc);
		// Only collect tokens for adjacent rules with matching declarations. Reuse the right
		// block for the next comparison so each block is visited at most once in source order.
		let mut cached = None;
		for (i, pair) in sheet.rules.windows(2).enumerate() {
			let [Rule::Style(left), Rule::Style(right)] = pair else { continue };
			if !mergeable(left) || !mergeable(right) || !same_declaration_shape(left, right, source) {
				continue;
			}
			if cached != Some(i) {
				previous.collect(left, source, &tokens, &mut trivia);
			}
			current.collect(right, source, &tokens, &mut trivia);
			if previous == current {
				joins.push(i + 1);
			}
			std::mem::swap(&mut previous, &mut current);
			cached = Some(i + 1);
		}
		drop(tokens);
		drop(text);

		if joins.is_empty() {
			return;
		}
		let Some(comma) = self.transformer.parse::<T![,]>(",") else { return };
		let mut joins = joins.into_iter().peekable();
		let mut index = 0;
		sheet.rules.dedup_by(|next, kept| {
			index += 1;
			if joins.next_if_eq(&index).is_none() {
				return false;
			}
			let (Rule::Style(next), Rule::Style(kept)) = (next, kept) else { unreachable!() };
			kept.rule.prelude.0.append(comma, &mut next.rule.prelude.0);
			// Keep the last block so the original cursors stay in source order.
			std::mem::swap(&mut kept.rule.block, &mut next.rule.block);
			true
		});
		self.transformer.mark_changed();
	}
}
