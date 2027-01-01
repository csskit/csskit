use crate::{
	MergeAdjacentRules, ReduceCalcExpressions, ReduceCharsetRule, ReduceColors, ReduceLengths, ReduceShorthandValues,
	ReduceTimeUnits, ReduceUrls, RemoveInertNodes, RemoveOverriddenDeclarations, transformer,
};
use bitmask_enum::bitmask;
use css_ast::CssMetadata;

transformer!(
	/// Runtime feature flags for the CSS minifier, enabling individual transforms.
	pub enum CssMinifierFeature[CssMetadata] {
		/// Enables the [ReduceCharsetRule] transformer.
		ReduceCharsetRule,
		/// Enables the [ReduceColors] transformer.
		ReduceColors,
		/// Enables the [ReduceLengths] transformer.
		ReduceLengths,
		/// Enables the [ReduceTimeUnits] transformer.
		ReduceTimeUnits,
		/// Enables the [ReduceCalcExpressions] transformer.
		ReduceCalcExpressions,
		/// Enables the [ReduceUrls] transformer.
		ReduceUrls,
		/// Enables the [ReduceShorthandValues] transformer.
		ReduceShorthandValues,
		/// Enables the [RemoveOverriddenDeclarations] transformer.
		RemoveOverriddenDeclarations,
		/// Enables the [RemoveInertNodes] transformer.
		RemoveInertNodes,
		/// Enables the [MergeAdjacentRules] transformer.
		MergeAdjacentRules,
	}
);

impl Default for CssMinifierFeature {
	fn default() -> Self {
		Self::none()
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::Transformer;
	use css_ast::{CssAtomSet, StyleSheet};
	use css_lexer::Lexer;
	use css_parse::{Arena, CursorCompactWriteSink, Parser};

	fn minify(source_text: &str, features: CssMinifierFeature) -> (String, bool) {
		let alloc = Arena::default();
		let lexer = Lexer::new(&CssAtomSet::ATOMS, source_text);
		let mut parser = Parser::new(&alloc, source_text, lexer);
		let mut result = parser.parse_entirely::<StyleSheet>().with_trivia();
		let mut output = String::with_capacity(source_text.len());
		if result.output.is_some() {
			let changed = Transformer::transform(&alloc, features, &CssAtomSet::ATOMS, &mut result);
			result.to_source_cursors(&mut CursorCompactWriteSink::new(&mut output));
			(output, changed)
		} else {
			panic!("Could not transform output");
		}
	}

	#[test]
	fn merges_after_color_reduction() {
		let input = ".a { color: rgba(255, 0, 0, 1.0) }
			.b { color: rgb(255, 0, 0) }
			.c { color: rgb(255 0 0) }
			.d { color: rgba(255 0 0 / 1) }
			.e { color: rgb(255 none none) }";
		let expected = ".a,.b,.c,.d,.e{color:red}";
		let features = CssMinifierFeature::all_bits();
		assert_eq!(minify(input, features), (expected.into(), true));
		assert_eq!(minify(expected, features), (expected.into(), false));
		assert_eq!(
			minify(input, CssMinifierFeature::ReduceColors).0,
			".a{color:red}.b{color:red}.c{color:red}.d{color:red}.e{color:red}"
		);
	}

	#[test]
	fn merges_whole_blocks_in_order() {
		let input = ".a{width:1px;color:red!important;} .b{width:1px;color:red!important}.c{width:2px}.d{width:2px}";
		let expected = ".a,.b{width:1px;color:red!important}.c,.d{width:2px}";
		assert_eq!(minify(input, CssMinifierFeature::MergeAdjacentRules), (expected.into(), true));
		assert!(!minify(input, CssMinifierFeature::none()).1);
	}

	#[test]
	fn skips_unsafe_or_non_adjacent_rules() {
		for input in [
			".a{color:red}.b{color:red!important}",
			".a{color:red}.b{color:tan}.c{color:red}",
			".a{color:red;width:1px}.b{width:1px;color:red}",
			".a{animation-name:Slide}.b{animation-name:slide}",
			".a{color:red}.b:future{color:red}",
			".a:hover{color:red}.b{color:red}",
			".a,.b{color:red}.c{color:red}",
			".a{color:red}.--b{color:red}",
			".a{color:red}.b{color:red;width:1px}",
			".a{color:red}.b{background:red}",
			".a{color:red}.b{color:blue}",
			".a{color:red}@media print{.x{color:red}}.b{color:red}",
			".a{color:red}.b{color:red;&:hover{width:1px}}",
			".a{color:red}. b{color:red}",
			".a{font-family:foo/**/bar}.b{font-family:foo bar}",
			".a{font-family:foo bar}.b{font-family:foo/**/bar}",
			".a{color:red}@media print{}.b{color:red}",
			".a{color:red}.x{}.b{color:red}",
			".a{color:red;&:hover{}}.b{color:red}",
			".a{color:red}@layer x;.b{color:red}",
			".a{color:red;&:hover{width:1px}}.b{color:red}",
			".a{--x:red}.b{--X:red}",
			".a{--x:1}.b{--x:1.0}",
			".a{width:16777216px}.b{width:16777217px}",
			r".a{--x:#\31 23}.b{--x:#123}",
			".a{--x:Foo}.b{--x:foo}",
			".a{--x:a/**/b}.b{--x:a b}",
			".a{unknown:Foo}.b{unknown:foo}",
			".a{color:var(--x)}.b{color:var(--X)}",
			".a{width:random(1px,5px)}.b{width:random(1px,6px)}",
			".a{color:red!important!important}.b{color:red!important}",
			".a{color:red}.b{color:red",
		] {
			assert_eq!(
				minify(input, CssMinifierFeature::MergeAdjacentRules),
				minify(input, CssMinifierFeature::none()),
				"{input}"
			);
		}
	}

	#[test]
	fn merges_matching_declarations_without_other_transforms() {
		for declaration in [
			"--x:red",
			"unknown:Foo",
			"color:var(--x)",
			"width:random(1px,5px)",
			"color:revert-rule",
			"color:red!important!important",
		] {
			let input = format!(".a{{{declaration}}}.b{{{declaration}}}");
			let expected = format!(".a,.b{{{declaration}}}");
			assert_eq!(minify(&input, CssMinifierFeature::MergeAdjacentRules), (expected, true), "{input}");
		}
	}

	#[test]
	fn merging_preserves_numeric_source() {
		for input in [
			".a{--n:12345678.1px}.b{--n:12345678.2px}",
			".a{--n:1.000000001}.b{--n:1.000000002}",
			".a{--n:1.000000001px}.b{--n:1.000000002px}",
			".a{--n:1}.b{--n:1.0}",
			".a{--n:1e-60}.b{--n:2e-60}",
			r".a{--n:1n}.b{--n:1.0\6e}",
		] {
			for trivia in [false, true] {
				for features in [CssMinifierFeature::none(), CssMinifierFeature::MergeAdjacentRules] {
					let alloc = Arena::default();
					let lexer = Lexer::new(&CssAtomSet::ATOMS, input);
					let mut result = Parser::new(&alloc, input, lexer).parse_entirely::<StyleSheet>();
					if trivia {
						result = result.with_trivia();
					}
					let changed = Transformer::transform(&alloc, features, &CssAtomSet::ATOMS, &mut result);
					let mut output = String::new();
					result.to_source_cursors(&mut output);
					assert_eq!(output, input, "trivia={trivia}, {features:?}");
					assert!(!changed, "{input}, trivia={trivia}, {features:?}");
				}
			}
		}
	}

	#[test]
	fn compaction_preserves_distinct_values_across_passes() {
		for input in [
			".a{width:1px}.b{width:1.00000001px}",
			".a{--n:12345678.1px}.b{--n:12345678.2px}",
			".a{--n:1.000000001}.b{--n:1.000000002}",
			".a{--x:1e-60}.b{--x:2e-60}",
		] {
			for features in [CssMinifierFeature::MergeAdjacentRules, CssMinifierFeature::all_bits()] {
				let first = minify(input, features);
				assert_eq!(first, (input.into(), false), "{features:?}");
				assert_eq!(minify(&first.0, features), first, "{features:?}");
			}
		}
	}

	#[test]
	fn unit_reduction_preserves_distinct_values_across_passes() {
		for (input, reduce) in [
			(".a{width:96px}.b{width:1.00000001in}", CssMinifierFeature::ReduceLengths),
			(".a{margin-left:-48px}.b{margin-left:-.50000001in}", CssMinifierFeature::ReduceLengths),
			(".a{width:0}.b{width:1e-60in}", CssMinifierFeature::ReduceLengths),
			(".a{animation-duration:.001s}.b{animation-duration:1.00000001ms}", CssMinifierFeature::ReduceTimeUnits),
			(".a{animation-delay:-.001s}.b{animation-delay:-1.00000001ms}", CssMinifierFeature::ReduceTimeUnits),
		] {
			for features in [reduce, reduce | CssMinifierFeature::MergeAdjacentRules, CssMinifierFeature::all_bits()] {
				let first = minify(input, features);
				assert_eq!(first, (input.into(), false), "{features:?}");
				assert_eq!(minify(&first.0, features), first, "{features:?}");
			}
		}
	}

	#[test]
	fn unit_conversion_does_not_round_before_merging() {
		use CssMinifierFeature as F;
		use css_parse::{CursorWriteSink, ToCursors};

		for (input, reduce) in [
			(".a{width:96px}.b{width:1.00000001in}", F::ReduceLengths),
			(".a{animation-duration:.001s}.b{animation-duration:1.00000001ms}", F::ReduceTimeUnits),
			(".a{width:32px}.b{width:.33333334in}", F::ReduceLengths),
			(".a{margin-left:-32px}.b{margin-left:-.33333334in}", F::ReduceLengths),
			(".a{width:37.79528px}.b{width:1.0000001cm}", F::ReduceLengths),
			(".a{width:3.779529px}.b{width:1.0000004mm}", F::ReduceLengths),
			(".a{width:.944887px}.b{width:1.0000054q}", F::ReduceLengths),
			(".a{width:1.3333335px}.b{width:1.0000001pt}", F::ReduceLengths),
			(".a{width:16.00001px}.b{width:1.0000006pc}", F::ReduceLengths),
			(".a{animation-duration:.063s}.b{animation-duration:63.000004ms}", F::ReduceTimeUnits),
			(".a{animation-delay:-.063s}.b{animation-delay:-63.000004ms}", F::ReduceTimeUnits),
			(".a{animation-duration:0s}.b{animation-duration:1e-45ms}", F::ReduceTimeUnits),
			(".a{animation-delay:-0s}.b{animation-delay:-1e-45ms}", F::ReduceTimeUnits),
		] {
			for features in [F::MergeAdjacentRules, reduce, reduce | F::MergeAdjacentRules, F::all_bits()] {
				let plain = |source: &str| {
					let alloc = Arena::default();
					let lexer = Lexer::new(&CssAtomSet::ATOMS, source);
					let mut result = Parser::new(&alloc, source, lexer).parse_entirely::<StyleSheet>().with_trivia();
					assert!(result.errors.is_empty() && result.output.is_some());
					Transformer::transform(&alloc, features, &CssAtomSet::ATOMS, &mut result);
					let mut plain = String::new();
					let text = result.edit(|_, text, _| (text, None)).unwrap();
					result.to_cursors(&mut CursorWriteSink::new(text, &mut plain));
					plain
				};
				let first = plain(input);
				assert_eq!(first, input, "{features:?}");
				assert_eq!(plain(&first), input, "{features:?}");
				let first = minify(input, features).0;
				assert_eq!(first, input, "{features:?}");
				assert_eq!(minify(&first, features).0, input, "{features:?}");
			}
		}
	}

	#[test]
	fn converts_exact_units() {
		for (value, expected) in [
			("2.54cm", "96px"),
			("25.4mm", "96px"),
			("101.6q", "96px"),
			("12pt", "16px"),
			("1.0000005pt", "1.333334px"),
			(".5pc", "8px"),
			(".5in", "48px"),
			("2pc", "2pc"),
			("1in", "1in"),
			("0rem", "0"),
			("0px", "0"),
		] {
			let input = format!(".a{{width:{value}}}");
			assert_eq!(minify(&input, CssMinifierFeature::ReduceLengths).0, format!(".a{{width:{expected}}}"));
		}
		assert_eq!(
			minify(".a{animation-delay:-500ms}", CssMinifierFeature::ReduceTimeUnits).0,
			".a{animation-delay:-.5s}"
		);
	}

	#[test]
	fn merges_equivalent_spellings_on_the_first_pass() {
		for (input, expected) in [
			(".a{--x:url( a )}.b{--x:url(a)}", ".a,.b{--x:url(a)}"),
			(r".a{--n:1px}.b{--n:1\70 x}", ".a,.b{--n:1px}"),
			(".a{width:16px}.b{width:12pt}", ".a,.b{width:16px}"),
			(".a{animation-delay:.5s}.b{animation-delay:500ms}", ".a,.b{animation-delay:.5s}"),
			(".a{width:1.0px}.b{width:1px}", ".a,.b{width:1px}"),
			(".a{opacity:0.50}.b{opacity:.5}", ".a,.b{opacity:.5}"),
			(r".a{font-family:\61 bc}.b{font-family:abc}", ".a,.b{font-family:abc}"),
		] {
			let features = CssMinifierFeature::all_bits();
			assert_eq!(minify(input, features), (expected.into(), true), "{input}");
			assert_eq!(minify(expected, features), (expected.into(), false), "{input}");
		}
	}

	#[test]
	fn class_selector_allows_comments_but_not_whitespace_after_dot() {
		for (input, valid) in [("./**/b", true), (". b", false), ("./**/ b", false)] {
			let alloc = Arena::default();
			let lexer = Lexer::new(&CssAtomSet::ATOMS, input);
			let result = Parser::new(&alloc, input, lexer).parse_entirely::<css_ast::SelectorList>();
			assert_eq!(result.output.is_some() && result.errors.is_empty(), valid, "{input}");
		}
	}

	#[test]
	fn skips_double_hyphens_exposed_by_escape_compaction() {
		for name in ["--b", r"\--b", r"\2d -b", r"\00002d-b"] {
			for (a, b) in [("a", name), (name, "a")] {
				let input = format!(".{a}{{color:red}}.{b}{{color:red}}");
				let expected = minify(&input, CssMinifierFeature::none());
				assert_eq!(minify(&input, CssMinifierFeature::all_bits()), expected, "{input}");
				assert_eq!(minify(&expected.0, CssMinifierFeature::all_bits()), expected, "{input}");
			}
		}
	}

	#[test]
	fn merges_after_trivia_and_inert_nodes_disappear() {
		let features = CssMinifierFeature::all_bits();
		for input in [
			".a{color:red}@media print{}.b{color:red}",
			".a{color:red}.x{}.b{color:red}",
			".a{color:red}/* boundary */.b{color:red}",
			".a{color:red}/**/.b{color:red}",
			".a{color:red}/*! keep */.b{color:red}",
			".a{color:red}.b{/* keep */color:red}",
			".a{color:/**/red}.b{color:red}",
			".a{color:red;&:hover{}}.b{color:red}",
			".a{color:red;@media print{}}.b{color:red}",
			r".a{color:red}./**/\62 {color:red}",
		] {
			let (output, changed) = minify(input, features);
			assert!(changed, "{input}");
			assert_eq!(output, ".a,.b{color:red}", "{input}");
			assert_eq!(minify(&output, features), (output, false), "{input}");
		}
	}

	#[test]
	fn merging_respects_trivia_enabled_after_transform() {
		for (input, expected, merged) in [
			(".a{font-family:a/**/b}.b{font-family:a b}", ".a{font-family:a/**/b}.b{font-family:a b}", false),
			(".a{font-family:a b}.b{font-family:a/**/b}", ".a{font-family:a b}.b{font-family:a/**/b}", false),
			(".a{color:red}.b{color:red}", ".a,.b{color:red}", true),
		] {
			for enable_before in [true, false] {
				let alloc = Arena::default();
				let lexer = Lexer::new(&CssAtomSet::ATOMS, input);
				let mut result = Parser::new(&alloc, input, lexer).parse_entirely::<StyleSheet>();
				if enable_before {
					result = result.with_trivia();
				}
				let changed =
					Transformer::transform(&alloc, CssMinifierFeature::all_bits(), &CssAtomSet::ATOMS, &mut result);
				let mut output = String::new();
				result.with_trivia().to_source_cursors(&mut CursorCompactWriteSink::new(&mut output));
				assert_eq!(output, expected, "{input}, enable_before={enable_before}");
				assert_eq!(changed, merged, "{input}, enable_before={enable_before}");
			}
		}
	}

	#[test]
	fn preserves_significant_comments_and_live_boundaries() {
		let features = CssMinifierFeature::all_bits();
		for input in [
			".a{font-family:foo/**/bar}.b{font-family:foo bar}",
			".a{color:red}@media print{.x{color:red}}.b{color:red}",
			".a{color:red;&:hover{width:1px}}.b{color:red}",
		] {
			assert_eq!(minify(input, features).0, input, "{input}");
		}
		let input = ".a{font-family:foo/**/bar}.b{font-family:foo/**/bar}";
		assert_eq!(minify(input, features).0, ".a,.b{font-family:foo/**/bar}");
	}

	#[test]
	fn merges_a_long_run_once() {
		let classes: Vec<_> = (0..4096).map(|i| format!(".item{i}")).collect();
		let input = classes.join("{width:1px}") + "{width:1px}";
		let expected = classes.join(",") + "{width:1px}";
		let features = CssMinifierFeature::all_bits();
		assert_eq!(minify(&input, features), (expected.clone(), true));
		assert_eq!(minify(&expected, features), (expected, false));
	}

	#[test]
	fn test_reduce_lengths_feature() {
		let input = "body { width: 0px; }";
		let (output, changed) = minify(input, CssMinifierFeature::ReduceLengths);
		assert!(changed);
		assert!(output.contains("width:0"), "Should apply length reduction, got: {}", output);
		assert!(!output.contains("0px"), "Should not contain 0px, got: {}", output);
	}

	#[test]
	fn test_no_features() {
		let input = "body { width: 0px; }";
		let (output, changed) = minify(input, CssMinifierFeature::none());
		assert!(!changed, "Should not make changes with no features enabled");
		assert!(output.contains("width:0px"));
	}

	#[test]
	fn test_changed_flag_accuracy() {
		let input = "body { width: 10px; }";
		let (_, changed) = minify(input, CssMinifierFeature::all_bits());
		assert!(!changed, "Should report no changes when no optimizations apply");
	}

	#[test]
	fn test_keeps_significant_whitespace() {
		for input in [
			"@charset \"utf-8\";",
			":is(a) b{color:red}",
			"[x] d{color:red}",
			"* e{color:red}",
			"a:not(.x) f{color:red}",
			"a.b c{color:red}",
			".a :hover{color:red}",
			"@supports foo(.a .b){a{color:red}}",
			"a{a: not(:has(> b)){}}",
		] {
			let (output, _) = minify(input, CssMinifierFeature::none());
			assert_eq!(output, input);
		}
	}

	#[test]
	fn test_compacts_significant_whitespace() {
		for (input, expected) in
			[(".a   .b{color:red}", ".a .b{color:red}"), ("a{--custom:.a\n\t.b}", "a{--custom:.a .b}")]
		{
			let (output, _) = minify(input, CssMinifierFeature::none());
			assert_eq!(output, expected);
		}
	}

	#[test]
	fn test_removes_trivia_whitespace() {
		for (input, expected) in [
			("a  ,  b {color: red}", "a,b{color:red}"),
			("a{color: rgb(255, 128, 0)}", "a{color:rgb(255,128,0)}"),
			("a{margin:  0   0 }", "a{margin:0 0}"),
			("a{color:red}\n\nb{color:blue}", "a{color:red}b{color:blue}"),
			("@media screen {\n\ta {\n\t\tcolor: red;\n\t}\n}", "@media screen{a{color:red}}"),
		] {
			let (output, _) = minify(input, CssMinifierFeature::none());
			assert_eq!(output, expected);
		}
	}

	#[test]
	fn preserves_angle_range_clamping() {
		let (output, _) = minify("a{font-style:oblique calc(50deg + 50deg)}", CssMinifierFeature::all_bits());
		assert_eq!(output, "a{font-style:oblique calc(100deg)}");
	}

	#[test]
	fn transforms_reduce_what_other_transforms_write() {
		for (input, expected) in
			[("a{width:calc(0px + 0px)}", "a{width:0}"), ("a{margin:calc(1px + 2px) calc(4px - 1px)}", "a{margin:3px}")]
		{
			let (output, changed) = minify(input, CssMinifierFeature::all_bits());
			assert!(changed, "should change {}", input);
			assert_eq!(output, expected, "input: {}", input);
		}
	}

	#[test]
	fn drops_stray_semicolons_between_nested_rules() {
		let (output, _) = minify("a{b{color:red};c{color:blue}}", CssMinifierFeature::all_bits());
		assert_eq!(output, "a{b{color:red}c{color:blue}}");
	}

	#[test]
	fn keeps_block_contents_in_source_order() {
		for (input, expected) in [
			("a{foo:a) b;color:red}", "a{foo:a) b;color:red}"),
			("a{width:1px;foo:a) b;color:red;height:2px}", "a{width:1px;foo:a) b;color:red;height:2px}"),
			("a{foo:a] b;color:red}", "a{foo:a] b;color:red}"),
			("a{*zoom:1;color:red}", "a{*zoom:1;color:red}"),
			("a{*zoom:1 ;color:red}", "a{*zoom:1;color:red}"),
			("a{color:red;*zoom:1;width:1px;*top:1}", "a{color:red;*zoom:1;width:1px;*top:1}"),
			("a{&:hover{color:red}color:blue}", "a{&:hover{color:red}color:blue}"),
			("a{width:1px;b{top:0}color:red;c{top:0}height:2px}", "a{width:1px;b{top:0}color:red;c{top:0}height:2px}"),
			("@page{margin:a) b;color:red}", "@page{margin:a) b;color:red}"),
			("a{color:red);width:1px}", "a{color:red);width:1px}"),
			("a{color:red ) ;width:1px}", "a{color:red);width:1px}"),
			("a{color:red));width:1px}", "a{color:red));width:1px}"),
			("a{color:red!important);width:1px}", "a{color:red!important);width:1px}"),
			("a{color:red);}", "a{color:red)}"),
			("@page{margin:1px);color:red}", "@page{margin:1px);color:red}"),
			("@font-face{font-family:a);src:url(x)}", "@font-face{font-family:a);src:url(x)}"),
		] {
			let (output, _) = minify(input, CssMinifierFeature::all_bits());
			assert_eq!(output, expected, "input: {}", input);
		}
	}

	#[test]
	fn keeps_what_ends_an_invalid_run() {
		for (input, expected) in [
			("a{top:0;)b{}width:1px;}", "a{top:0;)b{}width:1px}"),
			("a{top:0;) b {} c{} width:1px;}", "a{top:0;) b{}width:1px}"),
			("a{color:red)b{}width:1px;}", "a{color:red)b{}width:1px}"),
			("a{-->b{}width:1px;}", "a{-->b{}width:1px}"),
			("@media print{a{color:red;)b{}width:1px;}}", "@media print{a{color:red;)b{}width:1px}}"),
			("a{top:1px)color:red!important!important;left:0}", "a{top:1px)color:red!important!important;left:0}"),
			("a{margin-top:1px;)margin:2px}", "a{margin-top:1px;)margin:2px}"),
		] {
			let (output, _) = minify(input, CssMinifierFeature::all_bits());
			assert_eq!(output, expected, "input: {}", input);
		}
	}

	#[test]
	fn keeps_important_suffix_within_its_declaration() {
		for (input, expected) in [
			("a{color:red !foo;background:tan}", "a{color:red !foo;background:tan}"),
			// A value that ends in a `{}` block keeps its `;` when another declaration follows.
			("a{color:red !important {x};background:tan}", "a{color:red !important{x};background:tan}"),
			("a{color:red !foo {x};background:tan}", "a{color:red !foo{x};background:tan}"),
			("a{--x:{x};background:tan}", "a{--x:{x};background:tan}"),
			("a{--x:{x};}", "a{--x:{x}}"),
		] {
			let (output, _) = minify(input, CssMinifierFeature::all_bits());
			assert_eq!(output, expected, "input: {}", input);
		}
	}

	#[test]
	fn removes_declarations_with_duplicate_important() {
		let (output, changed) = minify("a{width:0px !important !important;height:0px}", CssMinifierFeature::all_bits());
		assert!(changed);
		assert_eq!(output, "a{height:0}");
	}

	#[test]
	fn test_color_mix_with_math_percentage_commits() {
		for (input, expected) in [
			("a{color:color-mix(in srgb, red calc(50%), blue)}", "a{color:purple}"),
			("a{color:color-mix(in srgb, red calc(50% + 50%), blue)!important}", "a{color:red!important}"),
			(
				"a{background-color:color-mix(in oklab, rgb(10 20 30) calc(100%/2), white)}",
				"a{background-color:#797f86}",
			),
		] {
			let (output, changed) = minify(input, CssMinifierFeature::all_bits());
			assert!(changed, "should change {}", input);
			assert_eq!(output, expected, "input: {}", input);
		}
	}
}
