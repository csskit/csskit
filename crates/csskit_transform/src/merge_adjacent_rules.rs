use crate::prelude::*;
use css_ast::{Rule, SelectorComponent, StyleRule, StyleSheet, StyleValue, VisitMut};
use css_lexer::{Cursor, Kind, Lexer};
use css_parse::{Arena, CursorCompactWriteSink, OutputTrivia, SourceCursor, T};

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

fn compact_candidate(
	style: &StyleRule,
	text: &str,
	alloc: &Arena,
	trivia: &mut OutputTrivia,
	output: &mut (String, String),
) -> bool {
	// A single unsupported selector would invalidate the whole list in some browsers.
	let [(selector, None)] = &style.rule.prelude.0[..] else { return false };
	let [SelectorComponent::Class(class)] = &selector.0[..] else { return false };
	// Only comments can disappear between the dot and the identifier. Whitespace changes the selector.
	let name: Cursor = class.name.into();
	let Some(gap) = text.get(class.dot.to_span().end().0 as usize..name.offset().0 as usize) else { return false };
	if !gap.is_empty() && !Lexer::new(&css_ast::CssAtomSet::ATOMS, gap).all(|c| c == Kind::Comment) {
		return false;
	}
	let block = &style.rule.block;
	// Escape compaction can expose a double hyphen, an invalid identifier start in CSS 2.1.
	if SourceCursor::from(name, name.str_slice(text)).parse(alloc).starts_with("--")
		|| block.close_curly.to_span().is_empty()
		|| !block.rules.is_empty()
		|| block.declarations.is_empty()
		|| block.declarations.iter().any(|d| {
			d.has_duplicate_important()
				|| matches!(
					d.value,
					StyleValue::Unknown(_)
						| StyleValue::Custom(_)
						| StyleValue::Unresolved(_)
						| StyleValue::RevertRule(_)
				)
		}) {
		return false;
	}

	// Compare the complete rewritten block, including case-sensitive names, order and importance.
	// Leave functions alone: different uses of e.g. random() can produce different values.
	// Callers can enable trivia after transforming. Both serializations must agree
	// across rules, since a comment can separate tokens differently from a space.
	let (plain, with_trivia) = output;
	plain.clear();
	with_trivia.clear();
	block.to_cursors(&mut CursorCompactWriteSink::with_source(text, &mut *plain));
	trivia.write(block, &mut CursorCompactWriteSink::with_source(text, &mut *with_trivia));
	!plain.contains('(') && !with_trivia.contains('(')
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
		let mut previous = (String::new(), String::new());
		let mut current = (String::new(), String::new());
		let mut trivia = self.transformer.trivia.with_trivia();
		let mut joins = css_parse::Vec::new_in(self.transformer.alloc());
		// Only surviving siblings are adjacent. A live at-rule, nested block or unsafe selector ends a run.
		for (index, rule) in sheet.rules.iter().enumerate() {
			if let Rule::Style(style) = rule
				&& compact_candidate(style, source, self.transformer.alloc(), &mut trivia, &mut current)
			{
				if current == previous {
					joins.push(index);
				}
				std::mem::swap(&mut previous, &mut current);
			} else {
				previous.0.clear();
				previous.1.clear();
			}
		}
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
