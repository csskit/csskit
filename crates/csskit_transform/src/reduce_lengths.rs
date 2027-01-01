use crate::prelude::*;
use css_ast::{CssTypes, DeclarationValue, Length, MathFunction, UnitlessZeroResolves, VisitMut, VisitNode};
use css_parse::{Declaration, format_in};

pub struct ReduceLengths<'a, 'ctx, N: NodeWithMetadata<CssMetadata>> {
	pub transformer: &'ctx Transformer<'a, CssMetadata, N, CssMinifierFeature>,
	/// Tracks how unitless zero resolves in the current declaration context. When visiting inside a declaration where
	/// unitless zero resolves to Number, we skip the converting zero lengths to unitless zero.
	unitless_zero_resolves: UnitlessZeroResolves,
	/// Depth of math-function nesting (`calc()`, `min()`, etc). Inside a math function a `0px`
	/// carries its `<length>` type, whereas a unitless `0` is a `<number>`; reducing one to the
	/// other changes the calc's resolved type, so zero-length reduction is suppressed while > 0.
	math_depth: u32,
}

impl<'a, 'ctx, N> Transform<'a, 'ctx, CssMetadata, N, CssMinifierFeature> for ReduceLengths<'a, 'ctx, N>
where
	N: NodeWithMetadata<CssMetadata>,
{
	fn skips_subtree(metadata: &CssMetadata) -> bool {
		!metadata.has_value_kinds(CssTypes::Length)
	}

	fn new(transformer: &'ctx Transformer<'a, CssMetadata, N, CssMinifierFeature>) -> Self {
		Self { transformer, unitless_zero_resolves: UnitlessZeroResolves::Number, math_depth: 0 }
	}
}

#[visitor]
impl<'a, 'ctx, N> VisitMut<'a> for ReduceLengths<'a, 'ctx, N>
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
		decl: &mut Declaration<'a, T, CssMetadata>,
	) -> VisitFlow {
		self.unitless_zero_resolves = decl.value.property_metadata().unitless_zero_resolves;
		VisitFlow::DESCEND
	}

	fn exit_declaration<T: DeclarationValue<'a, CssMetadata>>(&mut self, _decl: &mut Declaration<'a, T, CssMetadata>) {
		self.unitless_zero_resolves = UnitlessZeroResolves::Number;
	}

	fn visit_math_function<T>(&mut self, _math: &mut MathFunction<'a, T>) {
		self.math_depth += 1;
	}

	fn exit_math_function<T>(&mut self, _math: &mut MathFunction<'a, T>) {
		self.math_depth = self.math_depth.saturating_sub(1);
	}

	fn visit_length(&mut self, length: &mut Length) {
		// Inside a math function, `0px` and `0` differ in type; never reduce lengths here.
		if self.math_depth > 0 {
			return;
		}

		enum ResolvedType {
			UnitlessZero,
			UnitedZero,
			Resolved(f32),
			Unresolved,
		}

		let resolved = match length {
			Length::Zero(_) => ResolvedType::UnitlessZero,
			_ if Into::<f32>::into(*length) == 0.0 => ResolvedType::UnitedZero,
			_ => {
				if let Some(px) = length.to_px() {
					ResolvedType::Resolved(px)
				} else {
					ResolvedType::Unresolved
				}
			}
		};

		let can_reduce_to_unitless = self.unitless_zero_resolves == UnitlessZeroResolves::Length;

		let replacement =
			if can_reduce_to_unitless && matches!(resolved, ResolvedType::UnitedZero | ResolvedType::Resolved(0.0)) {
				"0"
			} else if let ResolvedType::Resolved(px) = resolved
				&& px.is_finite()
				&& !matches!(length, Length::Px(_))
			{
				let Some(compacted) =
					self.transformer.compact(format_in!(in self.transformer.alloc(), "{}px", px).into_str())
				else {
					return;
				};
				if compacted.len() > self.transformer.compacted_len(length) {
					return;
				}
				compacted
			} else {
				return;
			};
		// Exact CSS pixel ratios, using 1in = 2.54cm = 96px.
		let (numerator, denominator) = match length {
			_ if replacement == "0" => (1, 1),
			Length::Cm(_) => (4800, 127),
			Length::Mm(_) => (480, 127),
			Length::Q(_) => (120, 127),
			Length::In(_) => (96, 1),
			Length::Pc(_) => (16, 1),
			Length::Pt(_) => (4, 3),
			_ => return,
		};
		let source = self.transformer.to_source_cursor((*length).into());
		let number = replacement.strip_suffix("px").unwrap_or(replacement);
		if source.eq_scaled_number(numerator, denominator, number)
			&& let Some(reduced) = self.transformer.parse::<Length>(replacement)
		{
			self.transformer.replace(length, reduced);
		}
	}
}

#[cfg(test)]
mod tests {
	use crate::test_helpers::{assert_no_transform, assert_transform};
	use css_ast::{CssAtomSet, StyleSheet};

	#[test]
	fn test_reduce_zero_lengths() {
		assert_transform!(
			CssMinifierFeature::ReduceLengths,
			CssAtomSet,
			StyleSheet,
			"body { width: 0px; height: 0rem; margin: 0em; }",
			"body { width: 0; height: 0; margin: 0; }"
		);
	}

	#[test]
	fn test_length_shortening_guard() {
		assert_transform!(
			CssMinifierFeature::ReduceLengths,
			CssAtomSet,
			StyleSheet,
			"div { font-size: 12pt; }",
			"div { font-size: 16px; }"
		);
	}

	#[test]
	fn test_length_noop() {
		assert_no_transform!(CssMinifierFeature::ReduceLengths, CssAtomSet, StyleSheet, "body { width: 10rem; }");
	}

	#[test]
	fn test_compares_compacted_lengths() {
		assert_no_transform!(
			CssMinifierFeature::ReduceLengths,
			CssAtomSet,
			StyleSheet,
			"div { width: 0.000001in; height: 10px; }"
		);
	}

	#[test]
	fn test_unitless_zero_resolves_to_number() {
		// line-height is not safe to reduce to `0` as they're semantically different.
		assert_no_transform!(CssMinifierFeature::ReduceLengths, CssAtomSet, StyleSheet, "body { line-height: 0px; }");
		// tab-size is not safe to reduce to `0` as they're semantically different.
		assert_no_transform!(CssMinifierFeature::ReduceLengths, CssAtomSet, StyleSheet, "body { tab-size: 0px; }");
		// calc is not safe to reduce to `0` as it changes the return type
		assert_no_transform!(
			CssMinifierFeature::ReduceLengths,
			CssAtomSet,
			StyleSheet,
			"body { width: calc(100px - 0px); }"
		);
	}

	#[test]
	fn test_keeps_units_on_zero_outside_declarations() {
		assert_no_transform!(
			CssMinifierFeature::ReduceLengths,
			CssAtomSet,
			StyleSheet,
			"@media (min-width: 0px) { a { width: 1px; } }"
		);
		assert_no_transform!(
			CssMinifierFeature::ReduceLengths,
			CssAtomSet,
			StyleSheet,
			"@media (width >= 0em) { a { width: 1px; } }"
		);
	}

	#[test]
	fn test_unitless_zero_resolves_to_length() {
		assert_transform!(
			CssMinifierFeature::ReduceLengths,
			CssAtomSet,
			StyleSheet,
			"div { width: 0px; }",
			"div { width: 0; }"
		);
	}

	#[test]
	fn reduces_lengths_in_rules_nested_in_rules_without_lengths() {
		assert_transform!(
			CssMinifierFeature::ReduceLengths,
			CssAtomSet,
			StyleSheet,
			"div { color: red; & span { width: 0px; } }",
			"div { color: red; & span { width: 0; } }"
		);
	}
}
