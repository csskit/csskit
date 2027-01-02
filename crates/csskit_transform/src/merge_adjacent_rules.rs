use crate::prelude::*;
use css_ast::{Rule, SelectorComponent, StyleRule, StyleSheet, VisitMut};
use css_parse::{
	CursorCompactWriteSink, CursorInterleaveSink, CursorToSourceCursorSink, SemanticEq, SourceCursor, SourceCursorSink,
	T, Tokens, TriviaRun, Vec,
};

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

fn mergeable(style: &StyleRule, tokens: &Tokens) -> bool {
	let [(selector, None)] = &style.rule.prelude.0[..] else { return false };
	let [SelectorComponent::Class(_)] = &selector.0[..] else { return false };
	let block = &style.rule.block;
	!block.close_curly.to_span(tokens).is_empty() && block.rules.is_empty() && !block.declarations.is_empty()
}

// Value equality must preserve case-sensitive identifiers and token separators that
// SemanticEq ignores. Keep borrowed cursors, never a serialized copy of the block.
struct BlockTokens<'a, 's>(Vec<'a, SourceCursor<'s>>);

impl<'s> BlockTokens<'_, 's> {
	fn collect(&mut self, style: &StyleRule, source: &'s str, tokens: &Tokens, trivia: &[TriviaRun]) {
		self.0.clear();
		let block = &style.rule.block;
		let writer = CursorCompactWriteSink::new(&mut *self);
		block.to_cursors(&mut CursorToSourceCursorSink::new(tokens, source, writer));
		// With trivia, a/**/b and a b have different separators even if their AST cursors match.
		if !trivia.is_empty() {
			let start = block.open_curly.to_span(tokens).start();
			let first = trivia.partition_point(|run| tokens[run.end as usize].offset() < start);
			let mut sink = CursorToSourceCursorSink::new(tokens, source, CursorCompactWriteSink::new(self));
			block.to_cursors(&mut CursorInterleaveSink::new(
				&mut sink,
				tokens,
				&trivia[first..],
				block.close_curly.to_span(tokens).end(),
			));
		}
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

fn same_declaration_shape<'a>(a: &StyleRule<'a>, b: &StyleRule<'a>, tokens: &Tokens, text: &str) -> bool {
	let a = &a.rule.block.declarations;
	let b = &b.rule.block.declarations;
	a.len() == b.len()
		&& a.iter().zip(b).all(|(a, b)| {
			a.name.semantic_eq(&b.name, tokens, text)
				&& a.important.semantic_eq(&b.important, tokens, text)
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
		let trivia = self.transformer.trivia;
		let mut joins = Vec::new_in(alloc);
		// Only collect tokens for adjacent rules with matching declarations. Reuse the right
		// block for the next comparison so each block is visited at most once in source order.
		let mut cached = None;
		for (i, pair) in sheet.rules.windows(2).enumerate() {
			let [Rule::Style(left), Rule::Style(right)] = pair else { continue };
			if !mergeable(left, &tokens)
				|| !mergeable(right, &tokens)
				|| !same_declaration_shape(left, right, &tokens, source)
			{
				continue;
			}
			if cached != Some(i) {
				previous.collect(left, source, &tokens, trivia);
			}
			current.collect(right, source, &tokens, trivia);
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
