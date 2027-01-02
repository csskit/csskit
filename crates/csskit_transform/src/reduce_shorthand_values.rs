use crate::prelude::*;
use css_ast::{ColumnGapStyleValue, CssAtomSet, DeclarationValue, RowGapStyleValue, StyleValue, VisitMut, VisitNode};
use css_parse::{Cursor, CursorSink, Declaration, Kind, SemanticEq, ToCursors, TokenId, Tokens};

struct VaryingFunctionFinder<'a, 'ctx, N: NodeWithMetadata<CssMetadata>> {
	transformer: &'ctx Transformer<'a, CssMetadata, N, CssMinifierFeature>,
	found: bool,
}

impl<N: NodeWithMetadata<CssMetadata>> CursorSink for VaryingFunctionFinder<'_, '_, N> {
	fn append(&mut self, c: Cursor) {
		self.found |= c == Kind::Function && self.transformer.to_atom::<CssAtomSet>(c) == CssAtomSet::Random;
	}

	fn cursor(&self, id: TokenId) -> Cursor {
		self.transformer.tokens().cursor(id)
	}
}

/// Removes redundant parts from values of CSS shorthand declarations, for example `margin: 1px 1px 1px 1px` becomes
/// `margin: 1px`.
pub struct ReduceShorthandValues<'a, 'ctx, N: NodeWithMetadata<CssMetadata>> {
	pub transformer: &'ctx Transformer<'a, CssMetadata, N, CssMinifierFeature>,
}

impl<'a, 'ctx, N> ReduceShorthandValues<'a, 'ctx, N>
where
	N: NodeWithMetadata<CssMetadata>,
{
	fn values_equal<T: SemanticEq + ToCursors>(&self, first: &T, second: &T) -> bool {
		first.semantic_eq(second, &self.transformer.tokens(), &self.transformer.text())
			&& !self.may_vary_between_uses(first)
	}

	fn may_vary_between_uses(&self, value: &impl ToCursors) -> bool {
		let mut finder = VaryingFunctionFinder { transformer: self.transformer, found: false };
		value.to_cursors(&mut finder);
		finder.found
	}

	fn delete<T>(&self, value: &mut Option<T>) {
		*value = None;
		self.transformer.mark_changed();
	}

	fn reduce_two<T: SemanticEq + ToCursors>(&self, first: &T, second: &mut Option<T>) {
		if let Some(second_value) = second
			&& self.values_equal(second_value, first)
		{
			self.delete(second);
		}
	}

	fn reduce_four<T: SemanticEq + ToCursors>(
		&self,
		first: &T,
		second: &mut Option<T>,
		third: &mut Option<T>,
		fourth: &mut Option<T>,
	) {
		if let Some(fourth_value) = fourth {
			let Some(second_value) = second else { return };
			if !self.values_equal(fourth_value, second_value) {
				return;
			}
			self.delete(fourth);
		}
		if let Some(third_value) = third {
			if !self.values_equal(third_value, first) {
				return;
			}
			self.delete(third);
		}
		self.reduce_two(first, second);
	}
}

impl<'a, 'ctx, N> Transform<'a, 'ctx, CssMetadata, N, CssMinifierFeature> for ReduceShorthandValues<'a, 'ctx, N>
where
	N: NodeWithMetadata<CssMetadata>,
{
	fn skips_subtree(metadata: &CssMetadata) -> bool {
		!metadata.has_shorthands()
	}

	fn new(transformer: &'ctx Transformer<'a, CssMetadata, N, CssMinifierFeature>) -> Self {
		Self { transformer }
	}
}

#[visitor]
impl<'a, 'ctx, N> VisitMut<'a> for ReduceShorthandValues<'a, 'ctx, N>
where
	N: NodeWithMetadata<CssMetadata>,
{
	fn consider_node(&self, node: VisitNode) -> VisitFlow {
		if node.rule_subtree_metadata().is_some_and(|meta| Self::skips_subtree(&meta)) {
			return VisitFlow::SKIP_CHILDREN;
		}
		VisitFlow::DESCEND
	}

	fn enter_declaration<T: DeclarationValue<'a, CssMetadata>>(
		&mut self,
		declaration: &mut Declaration<'a, T, CssMetadata>,
	) -> VisitFlow {
		if declaration.metadata().has_substitution() { VisitFlow::SKIP_CHILDREN } else { VisitFlow::DESCEND }
	}

	fn visit_style_value(&mut self, _value: &mut StyleValue<'a>) -> VisitFlow {
		VisitFlow::SKIP_CHILDREN
	}

	fn exit_style_value(&mut self, value: &mut StyleValue<'a>) {
		match value {
			StyleValue::Margin(value) => {
				let value = &mut **value;
				self.reduce_four(&value.0, &mut value.1, &mut value.2, &mut value.3);
			}
			StyleValue::Padding(value) => {
				let value = &mut **value;
				self.reduce_four(&value.0, &mut value.1, &mut value.2, &mut value.3);
			}
			StyleValue::Inset(value) => {
				let value = &mut **value;
				self.reduce_four(&value.0, &mut value.1, &mut value.2, &mut value.3);
			}
			StyleValue::BorderColor(value) => {
				let value = &mut **value;
				self.reduce_four(&value.0, &mut value.1, &mut value.2, &mut value.3);
			}
			StyleValue::BorderStyle(value) => {
				let value = &mut **value;
				self.reduce_four(&value.0, &mut value.1, &mut value.2, &mut value.3);
			}
			StyleValue::BorderWidth(value) => {
				let value = &mut **value;
				self.reduce_four(&value.0, &mut value.1, &mut value.2, &mut value.3);
			}
			StyleValue::BorderRadius(value) => {
				let value = &mut **value;
				self.reduce_four(&value.0, &mut value.1, &mut value.2, &mut value.3);
				if let Some((_, first, second, third, fourth)) = &mut value.4 {
					self.reduce_four(first, second, third, fourth);
				}
			}
			StyleValue::Gap(value) => {
				let value = &mut **value;
				if let Some(second) = &value.1
					&& gap_values_equal(&value.0, second, &self.transformer.tokens(), &self.transformer.text())
					&& !self.may_vary_between_uses(second)
				{
					self.delete(&mut value.1);
				}
			}
			StyleValue::Overflow(value) => {
				let value = &mut **value;
				self.reduce_two(&value.0, &mut value.1);
			}
			_ => {}
		}
	}
}

pub(crate) fn gap_values_equal<'a>(
	first: &RowGapStyleValue<'a>,
	second: &ColumnGapStyleValue<'a>,
	tokens: &Tokens,
	source_text: &str,
) -> bool {
	match (first, second) {
		(RowGapStyleValue::Normal(first), ColumnGapStyleValue::Normal(second)) => {
			first.semantic_eq(second, tokens, source_text)
		}
		(RowGapStyleValue::LengthPercentage(first), ColumnGapStyleValue::LengthPercentage(second)) => {
			first.semantic_eq(second, tokens, source_text)
		}
		(RowGapStyleValue::LineWidth(first), ColumnGapStyleValue::LineWidth(second)) => {
			first.semantic_eq(second, tokens, source_text)
		}
		_ => false,
	}
}

#[cfg(test)]
mod tests {
	use crate::test_helpers::{assert_no_transform, assert_transform};
	use css_ast::{CssAtomSet, StyleSheet};

	#[test]
	fn reduces_equal_math_functions() {
		assert_transform!(
			CssMinifierFeature::ReduceShorthandValues,
			CssAtomSet,
			StyleSheet,
			"a { margin: calc(1px + 2em) calc(1px + 2em); padding: calc(2 * 3em) calc(2 * 3em); inset: round(up, 5em, 2px) round(up, 5em, 2px); }",
			"a { margin: calc(1px + 2em); padding: calc(2 * 3em); inset: round(up, 5em, 2px); }"
		);
	}

	#[test]
	fn keeps_math_functions_with_different_operators() {
		assert_no_transform!(
			CssMinifierFeature::ReduceShorthandValues,
			CssAtomSet,
			StyleSheet,
			"a { margin: calc(1px + 2em) calc(1px - 2em); padding: calc(3em * 2) calc(3em / 2); inset: round(up, 5em, 2px) round(down, 5em, 2px); }"
		);
	}

	#[test]
	fn keeps_math_functions_with_different_rounding_arguments() {
		assert_no_transform!(
			CssMinifierFeature::ReduceShorthandValues,
			CssAtomSet,
			StyleSheet,
			"a { margin: round(5em, 2px) round(up, 5em, 2px); padding: round(5em) round(5em, 1px); }"
		);
	}

	#[test]
	fn keeps_values_with_random_functions() {
		assert_no_transform!(
			CssMinifierFeature::ReduceShorthandValues,
			CssAtomSet,
			StyleSheet,
			"a { margin: calc(1em + random(1px, 9px)) calc(1em + random(1px, 9px)); padding: random(1px, 9px) random(1px, 9px); inset: RANDOM(1px, 9px) RANDOM(1px, 9px); gap: calc(2 * random(1px, 9px)) calc(2 * random(1px, 9px)); }"
		);
	}

	#[test]
	fn keeps_values_which_may_substitute_random_functions() {
		assert_no_transform!(
			CssMinifierFeature::ReduceShorthandValues,
			CssAtomSet,
			StyleSheet,
			"a { margin: calc(1em + --f()) calc(1em + --f()); padding: calc(1em + inherit(--x)) calc(1em + inherit(--x)); inset: calc(1em + random-item(--x, 1px, 2px)) calc(1em + random-item(--x, 1px, 2px)); gap: calc(1em + --f()) calc(1em + --f()); }"
		);
	}

	#[test]
	fn keeps_colors_with_substitutions_in_channels() {
		assert_no_transform!(
			CssMinifierFeature::ReduceShorthandValues,
			CssAtomSet,
			StyleSheet,
			"a { border-color: rgb(0 0 random-item(auto, 10 / 50%, 20)) rgb(0 0 random-item(auto, 10 / 50%, 20)); } b { border-color: rgb(from red r g random-item(auto, b, r)) rgb(from red r g random-item(auto, b, r)); } c { border-color: rgb(0 0 var(--x, 10 / 50%)) rgb(0 0 var(--x, 10 / 50%)); }"
		);
	}

	#[test]
	fn keeps_values_with_escaped_random_functions() {
		assert_no_transform!(
			CssMinifierFeature::ReduceShorthandValues,
			CssAtomSet,
			StyleSheet,
			"a { margin: calc(1px + (1px r\\61ndom-item(auto, + 2px, + 9px))) calc(1px + (1px r\\61ndom-item(auto, + 2px, + 9px))); padding: r\\61ndom(1px, 9px) r\\61ndom(1px, 9px); inset: calc(1em + inh\\65rit(--x)) calc(1em + inh\\65rit(--x)); gap: calc(1em + \\2d-f()) calc(1em + \\2d-f()); }"
		);
	}

	#[test]
	fn reduces_four_value_shorthands() {
		assert_transform!(
			CssMinifierFeature::ReduceShorthandValues,
			CssAtomSet,
			StyleSheet,
			"a { margin: 1px 1px 1px 1px; padding: 1px 2px 1px 2px; inset: 1px 2px 3px 2px; }",
			"a { margin: 1px; padding: 1px 2px; inset: 1px 2px 3px; }"
		);
	}

	#[test]
	fn reduces_shorthands_in_nested_rules() {
		assert_transform!(
			CssMinifierFeature::ReduceShorthandValues,
			CssAtomSet,
			StyleSheet,
			"@media print { a { margin: 1px 1px; } } b { c { padding: 2px 2px; } }",
			"@media print { a { margin: 1px; } } b { c { padding: 2px; } }"
		);
	}

	#[test]
	fn reduces_border_and_overflow_shorthands() {
		assert_transform!(
			CssMinifierFeature::ReduceShorthandValues,
			CssAtomSet,
			StyleSheet,
			"a { border-color: red red red red; border-radius: 10px 10px 10px 10px / 5px 5px 5px 5px; border-style: solid solid; border-width: 1px 2px 1px 2px; gap: 1px 1px; overflow: hidden hidden; }",
			"a { border-color: red; border-radius: 10px / 5px; border-style: solid; border-width: 1px 2px; gap: 1px; overflow: hidden; }"
		);
	}

	#[test]
	fn keeps_irreducible_shorthands() {
		assert_no_transform!(
			CssMinifierFeature::ReduceShorthandValues,
			CssAtomSet,
			StyleSheet,
			"a { margin: 1px 2px 3px 4px; }"
		);
	}

	#[test]
	fn keeps_shorthands_using_substitution() {
		assert_no_transform!(
			CssMinifierFeature::ReduceShorthandValues,
			CssAtomSet,
			StyleSheet,
			"a { margin: var(--a) var(--a); gap: var(--g) var(--g); }"
		);
	}

	#[test]
	fn keeps_declarations_intact() {
		assert_no_transform!(
			CssMinifierFeature::ReduceShorthandValues,
			CssAtomSet,
			StyleSheet,
			"a { border-width: 1px; border-style: solid; border-color: red; margin-top: 1px; margin: 2px; }"
		);
	}
}
