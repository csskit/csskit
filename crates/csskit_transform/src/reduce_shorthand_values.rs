use crate::prelude::*;
use css_ast::{
	AutoOr, BoxSize, CalcableValue, ColumnGapStyleValue, CssAtomSet, DeclarationValue, FlexBasisStyleValue,
	FlexStyleValue, LengthPercentage, NoneOr, NumericValue, RowGapStyleValue, StyleValue, Value, VisitMut, VisitNode,
	WidthStyleValue,
};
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

	/// Removes the parts of a `flex` value which match what the shorthand sets when they are omitted: `1` for
	/// `flex-grow` and `flex-shrink`, and `0%` for `flex-basis`.
	///
	/// A `flex-basis` of `0px` is not the same as `0%`, which behaves as `content` when the size of the container is
	/// indefinite. It can only be written as `0` after both numbers, as any earlier `0` is read as one of them, so it is
	/// written as `0q` when `flex-shrink` can be omitted.
	fn reduce_flex(&self, value: &mut FlexStyleValue<'a>) {
		let NoneOr::Some(flex) = &mut value.0 else { return };
		let basis = match &flex.flex_basis {
			Some(FlexBasisStyleValue::Width(WidthStyleValue(AutoOr::Some(Value::Literal(
				BoxSize::LengthPercentage(basis),
			))))) => match &basis.0 {
				CalcableValue::Literal(basis) => Some(*basis),
				// Without both numbers before it, a math function is parsed as one of them.
				_ => return,
			},
			_ => None,
		};
		let (grows_by_one, shrinks_by_one) = match &flex.flex_grow {
			// The basis in `calc(1px + 1%) 1 0` is parsed as `flex-grow`.
			Some((grow, _)) if !matches!(grow.0.0, NumericValue::Literal(_)) => return,
			Some((grow, shrink)) => (grow.0.0 == 1.0, shrink.as_ref().is_none_or(|shrink| shrink.0.0 == 1.0)),
			None => (true, true),
		};

		match basis {
			Some(LengthPercentage::Percent(percent)) => {
				if percent.value() == 0.0 && flex.flex_grow.is_some() {
					self.delete(&mut flex.flex_basis);
				}
			}
			Some(length) if f32::from(length) == 0.0 => {
				let zero = if shrinks_by_one { "0q" } else { "0" };
				// This is not only for longer lengths, the `0` in `1 1 0` needs a unit once the numbers are removed.
				if self.transformer.compacted_len(&length) != zero.len() {
					let Some(reduced) = self.transformer.parse::<FlexBasisStyleValue>(zero) else { return };
					self.transformer.replace(&mut flex.flex_basis, Some(reduced));
				}
			}
			_ => {}
		}
		if grows_by_one && shrinks_by_one && flex.flex_basis.is_some() {
			if flex.flex_grow.is_some() {
				self.delete(&mut flex.flex_grow);
			}
		} else if shrinks_by_one && let Some((_, shrink @ Some(_))) = &mut flex.flex_grow {
			self.delete(shrink);
		}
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
			StyleValue::Flex(value) => self.reduce_flex(value),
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
	fn removes_flex_parts_which_match_their_defaults() {
		assert_transform!(
			CssMinifierFeature::ReduceShorthandValues,
			CssAtomSet,
			StyleSheet,
			"a { flex: 0 1 0%; } b { flex: 2 2 0%; } c { flex: 1 0%; } d { flex: 1 1 10px; } e { flex: 1 auto; } f { flex: 0 1 auto; } g { flex: 2 1; } h { flex: 50% 1 1; }",
			"a { flex: 0; } b { flex: 2 2; } c { flex: 1; } d { flex: 10px; } e { flex: auto; } f { flex: 0 auto; } g { flex: 2; } h { flex: 50%; }"
		);
	}

	#[test]
	fn reduces_zero_length_flex_basis() {
		assert_transform!(
			CssMinifierFeature::ReduceShorthandValues,
			CssAtomSet,
			StyleSheet,
			"a { flex: 0 1 0px; } b { flex: 1 0 0rem; } c { flex: 1 1 0px; } d { flex: 1 1 0; } e { flex: 1 0px; } f { flex: 0px 2 3; } g { flex: 2 0rem; } h { flex: 0px; } i { flex: 0 0 0q; }",
			"a { flex: 0 0q; } b { flex: 1 0 0; } c { flex: 0q; } d { flex: 0q; } e { flex: 0q; } f { flex: 2 3 0; } g { flex: 2 0q; } h { flex: 0q; } i { flex: 0 0 0; }"
		);
	}

	#[test]
	fn keeps_flex_parts_which_change_the_value() {
		assert_no_transform!(
			CssMinifierFeature::ReduceShorthandValues,
			CssAtomSet,
			StyleSheet,
			"a { flex: 0; } b { flex: 0q; } c { flex: 2 0q; } d { flex: 0 0; } e { flex: 0 2 0; } f { flex: 0%; } g { flex: none; } h { flex: 1 0 auto; } i { flex: 1 1 var(--b); } j { flex: 0 1 calc(0% + 1px); } k { flex: 0 0 0; } l { flex: calc(0% + 1px) 1 0; }"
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
