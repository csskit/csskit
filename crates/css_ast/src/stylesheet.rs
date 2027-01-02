use crate::{
	CssAtomSet, CssMetadata, StyleValue, rules,
	stylerule::{NestedGroupRule, StyleRule},
};
use css_lexer::{Kind, KindSet};
use css_parse::Vec;
use css_parse::{
	BadDeclaration, Box, ComponentValues, Cursor, Diagnostic, NodeWithMetadata, Parse, Parser, Peek, QualifiedRule,
	Result as ParserResult, RuleVariants, SimpleBlock, StyleSheet as StyleSheetTrait, T, UnknownRuleBlock,
};
use csskit_derives::*;
use csskit_proc_macro::node;

#[cfg(feature = "visitable")]
use crate::{
	PropertyKind,
	visit::{NodeId, QueryableNode},
};
#[cfg(feature = "visitable")]
use css_parse::Tokens;

/// <https://drafts.csswg.org/cssom-1/#the-cssstylesheet-interface>
#[node]
#[derive(ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
pub struct StyleSheet<'a> {
	pub rules: Vec<'a, Rule<'a>>,
	#[to_cursors(skip)]
	#[cfg_attr(feature = "serde", serde(skip))]
	#[cfg_attr(feature = "visitable", visit(skip))]
	meta: CssMetadata,
}

impl<'a> NodeWithMetadata<CssMetadata> for StyleSheet<'a> {
	fn metadata(&self) -> CssMetadata {
		self.meta
	}
}

impl<'a> Peek<'a> for StyleSheet<'a> {
	const PEEK_KINDSET: KindSet = KindSet::ANY;
}

// A StyleSheet represents the root node of a CSS-like language.
// The StyleSheet trait represents an abstraction of this, which allows for
// alternate implementations such as SCSS.
// AtRules vs QualifiedRules are differentiated by two different functions.
impl<'a> Parse<'a> for StyleSheet<'a> {
	fn parse(p: &mut Parser<'a>) -> ParserResult<Self> {
		let (rules, meta) = Self::parse_stylesheet(p)?;
		Ok(Self { rules, meta })
	}
}

impl<'a> StyleSheetTrait<'a, CssMetadata> for StyleSheet<'a> {
	type Rule = Rule<'a>;
}

macro_rules! apply_rules {
	($macro: ident) => {
		$macro! {
			Charset(CharsetRule): CssAtomSet::Charset,
			ColorProfile(ColorProfileRule<'a>): CssAtomSet::ColorProfile,
			Container(ContainerRule<'a>): CssAtomSet::Container,
			CounterStyle(CounterStyleRule<'a>): CssAtomSet::CounterStyle,
			CustomMedia(CustomMediaRule<'a>): CssAtomSet::CustomMedia,
			FontFace(FontFaceRule<'a>): CssAtomSet::FontFace,
			FontFeatureValues(FontFeatureValuesRule<'a>): CssAtomSet::FontFeatureValues,
			FontPaletteValues(FontPaletteValuesRule<'a>): CssAtomSet::FontPaletteValues,
			Keyframes(KeyframesRule<'a>): CssAtomSet::Keyframes,
			Layer(LayerRule<'a>): CssAtomSet::Layer,
			Media(MediaRule<'a>): CssAtomSet::Media,
			Namespace(NamespaceRule): CssAtomSet::Namespace,
			Page(PageRule<'a>): CssAtomSet::Page,
			Property(PropertyRule<'a>): CssAtomSet::Property,
			Scope(ScopeRule<'a>): CssAtomSet::Scope,
			StartingStyle(StartingStyleRule<'a>): CssAtomSet::StartingStyle,

			// Deprecated Rules
			Document(DocumentRule<'a>): CssAtomSet::Document,

			// Vendor Prefixed
			WebkitKeyframes(WebkitKeyframesRule<'a>): CssAtomSet::_WebkitKeyframes,

			// https://developer.mozilla.org/en-US/docs/Web/CSS/Mozilla_Extensions#at-rules
			MozDocument(MozDocumentRule<'a>): CssAtomSet::_MozDocument,
		}
	};
}

#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(self), queryable(skip))]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(node_kinds = Unknown | Effective, property_kinds = Name)]
pub struct UnknownAtRule<'a> {
	pub name: T![AtKeyword],
	pub prelude: UnknownAtRulePrelude<'a>,
	pub block: Option<SimpleBlock<'a>>,
	#[semantic_eq(skip)]
	pub semicolon: Option<T![;]>,
}

#[node]
#[derive(Parse, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[parse(stop = KindSet::LEFT_CURLY_OR_SEMICOLON)]
#[derive(csskit_derives::NodeWithMetadata)]
pub struct UnknownAtRulePrelude<'a>(pub ComponentValues<'a>);

#[cfg(feature = "visitable")]
impl<'a> QueryableNode for UnknownAtRule<'a> {
	const NODE_ID: NodeId = NodeId::UnknownAtRule;

	fn get_property(&self, kind: PropertyKind, _tokens: &Tokens) -> Option<Cursor> {
		match kind {
			PropertyKind::Name => Some(self.name.into()),
			_ => None,
		}
	}
}

#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(node_kinds = Unknown | Effective)]
pub struct UnknownQualifiedRule<'a>(
	pub QualifiedRule<'a, UnknownRuleBlock<'a>, StyleValue<'a>, NestedGroupRule<'a>, CssMetadata>,
);

macro_rules! rule {
    ( $(
        $name: ident($ty: ident$(<$a: lifetime>)?): $str: pat,
    )+ ) => {
		/// <https://drafts.csswg.org/cssom-1/#the-cssrule-interface>
		#[node]
		#[derive(ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
		#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable))]
		#[cfg_attr(feature = "serde", derive(serde::Serialize), serde(untagged))]
		#[derive(csskit_derives::NodeWithMetadata)]
		pub enum Rule<'a> {
			$(
				$name(Box<'a, rules::$ty$(<$a>)?>),
			)+
			Import(Box<'a, rules::ImportRule<'a>>),
			Supports(Box<'a, rules::SupportsRule<'a>>),

			UnknownAt(Box<'a, UnknownAtRule<'a>>),
			Style(Box<'a, StyleRule<'a>>),
			Unknown(Box<'a, UnknownQualifiedRule<'a>>),
			BadDeclaration(Box<'a, BadDeclaration<'a>>)
		}
	}
}

apply_rules!(rule);

impl<'a> RuleVariants<'a> for Rule<'a> {
	type DeclarationValue = StyleValue<'a>;
	type Metadata = CssMetadata;

	fn parse_at_rule(p: &mut Parser<'a>, c: Cursor) -> ParserResult<Self> {
		let checkpoint = p.checkpoint();
		macro_rules! parse_rule {
			( $(
				$name: ident($ty: ident$(<$a: lifetime>)?): $atoms: pat,
			)+ ) => {
				match p.to_atom::<CssAtomSet>(c) {
					$($atoms => p.parse::<Box<rules::$ty>>().map(Self::$name),)+
					CssAtomSet::Import => p.parse::<rules::ImportRule>().map(|r| Self::Import(Box::new_in(p.alloc(), r))),
					CssAtomSet::Supports => p.parse::<rules::SupportsRule>().map(|r| Self::Supports(Box::new_in(p.alloc(), r))),
					_ => Err(Diagnostic::new(p.next(), Diagnostic::unexpected))?,
				}
			}
		}
		let rule = apply_rules!(parse_rule)?;
		let ended = match &rule {
			Self::Charset(r) => r.semicolon.is_some(),
			Self::Import(r) => r.semicolon.is_some(),
			Self::Namespace(r) => r.semicolon.is_some(),
			Self::CustomMedia(r) => r.semicolon.is_some(),
			Self::Layer(r) => r.semicolon.is_some() || r.block.is_some(),
			_ => true,
		};
		let next = p.peek_n(1);
		if ended || next == Kind::Eof {
			return Ok(rule);
		}
		if next == Kind::RightCurly {
			p.consume_trivia_as_leading();
			return Ok(rule);
		}
		p.rewind(checkpoint);
		let unknown = p.parse::<Box<UnknownAtRule>>()?;
		p.diagnose(Diagnostic::new(next, Diagnostic::unexpected));
		Ok(Self::UnknownAt(unknown))
	}

	fn parse_unknown_at_rule(p: &mut Parser<'a>, _name: Cursor) -> ParserResult<Self> {
		p.parse::<Box<UnknownAtRule>>().map(Self::UnknownAt)
	}

	fn parse_qualified_rule(p: &mut Parser<'a>, _name: Cursor) -> ParserResult<Self> {
		p.parse::<Box<StyleRule>>().map(Self::Style)
	}

	fn parse_unknown_qualified_rule(p: &mut Parser<'a>, _name: Cursor) -> ParserResult<Self> {
		p.parse::<Box<UnknownQualifiedRule>>().map(Self::Unknown)
	}

	fn bad_declaration(declaration: Box<'a, BadDeclaration<'a>>) -> Option<Self> {
		Some(Self::BadDeclaration(declaration))
	}
}

impl<'a> Peek<'a> for Rule<'a> {
	const PEEK_KINDSET: KindSet = KindSet::ANY;
}

impl<'a> Parse<'a> for Rule<'a> {
	fn parse(p: &mut Parser<'a>) -> ParserResult<Self> {
		Self::parse_rule_variants(p)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::CssAtomSet;
	use css_parse::{assert_formats, assert_parse, assert_parse_recovers};

	#[test]
	fn test_writes() {
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "body{}");
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "body{color:red;}");
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "a{b{color:red};c{color:blue}}");
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "body,tr:nth-child(n-1){}");
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "body{width:1px;}");
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "body{width:1px;}.a{width:2px;}");
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "one:1;a{two:2}");
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "a{color:random-item({fixed 0},red,blue);width:1px}", |sheet| {
			let Some(Rule::Style(style)) = sheet.rules.first() else { panic!("expected a style rule") };
			assert_eq!(style.rule.block.declarations.len(), 2);
			assert!(!sheet.metadata().has_unknown());
		});
		assert_parse!(CssAtomSet::ATOMS, Rule, "@media screen{}", Rule::Media(_));
		assert_parse!(CssAtomSet::ATOMS, Rule, "@layer foo{}", Rule::Layer(_));
	}

	#[test]
	fn cdc_in_unknown_rule_block() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "={-->}", "={-->}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "={-->", "={-->}");
	}

	#[test]
	fn unclosed_top_level_starting_style() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@starting-style {a", "@starting-style {a}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@starting-style {a}", "@starting-style {a}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@starting-style {b:c;}", "@starting-style {b:c;}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@starting-style {b:c;", "@starting-style {b:c;}");
	}

	#[test]
	fn stray_close_bracket_in_block() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "%{)", "%{)}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "t% {90)", "t% {90)}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "{--ty-2% {90)", "{--ty-2% {90)}}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "{--ty-2% {90)}}", "{--ty-2% {90)}}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "{--ty-2% {90})}", "{--ty-2% {90})}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "%{]", "%{]}");
	}

	#[test]
	fn bad_declaration_in_style_rule_is_diagnosed() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{c d;}", "a{c d;}");
	}

	#[test]
	fn bad_top_level_rule_keeps_tokens() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "+10", "+10");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "url(foo)", "url(foo)");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{color:red}+10", "a{color:red}+10");
	}

	#[test]
	fn top_level_custom_property_keeps_comment() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "--x: /**/ ;", "--x: /**/ ;");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "--x:/**/;", "--x:/**/;");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "--x: /**/ red;", "--x: /**/ red;");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "--x: /**/ --x:/**/", "--x: /**/ --x:/**/");
	}

	#[test]
	fn at_rule_block_keeps_comment_after_stray() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@m{]/**/ a}", "@m{]/**/ a}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@m{]/**/ a", "@m{]/**/ a}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@media{]/**/ }", "@media{]/**/ }");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@import {'\n/**/ a;", "@import {'\n/**/ a;}");
	}

	#[test]
	fn comments_between_rules_are_kept() {
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "/* x */ a{}");
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "a{} /* x */ b{}");
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "a{}\n/* x */\n/* y */\nb{}");
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "a{}\n/* x */");
	}

	#[test]
	fn comments_before_stray_semicolons_are_kept() {
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "a{/* x */;}");
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "a{b:c;/* x */;/* y */ d:e}");
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "@media print{/* x */;a{}}");
	}

	#[test]
	fn stray_top_level_closer_keeps_tokens() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "}", "}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, ")", ")");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "]", "]");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{}}b{}", "a{}}b{}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "P0A}808G", "P0A}808G");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a b 1%);c:d;}e{}", "a b 1%);c:d;}e{}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{b:url(/x}c{d:e}", "a{b:url(/x}c{d:e})}");
	}

	#[test]
	fn formatting_keeps_comments_between_rules() {
		assert_formats!(
			CssAtomSet::ATOMS,
			StyleSheet,
			"/* note */ .a { /* why */ color: red; }",
			r#"
/* note */
.a {
	/* why */
	color:red;
}
"#
		);
		assert_formats!(
			CssAtomSet::ATOMS,
			StyleSheet,
			r#"
a{b:c;} /* x */

/* y */
d{e:f;}
/* z */"#,
			r#"
a {
	b:c;
} /* x */
/* y */
d {
	e:f;
}
/* z */
"#
		);
		assert_formats!(
			CssAtomSet::ATOMS,
			StyleSheet,
			"@media print{/* x */ a{b:c;}}",
			r#"
@media print {
	/* x */
	a {
		b:c;
	}
}
"#
		);
	}

	#[test]
	fn formatting_keeps_comments_in_declaration_blocks() {
		assert_formats!(
			CssAtomSet::ATOMS,
			StyleSheet,
			r#"
a{b:c; /* x */
/* y */ d:e}"#,
			r#"
a {
	b:c; /* x */
	/* y */
	d:e}
"#
		);
		assert_formats!(
			CssAtomSet::ATOMS,
			StyleSheet,
			"a{/* x */}",
			r#"
a {
	/* x */
}
"#
		);
		assert_formats!(
			CssAtomSet::ATOMS,
			StyleSheet,
			"a{b:c /* x */;}",
			r#"
a {
	b:c /* x */;
}
"#
		);
	}

	#[test]
	fn formatting_keeps_comments_in_selectors() {
		assert_formats!(CssAtomSet::ATOMS, StyleSheet, "a/* x */.b /* y */ .c{}", "a/* x */.b /* y */ .c {}\n");
		assert_formats!(
			CssAtomSet::ATOMS,
			StyleSheet,
			r#"
a, /* x */
b /* y */
{c:d;}"#,
			r#"
a, /* x */
b /* y */ {
	c:d;
}
"#
		);
	}

	#[test]
	fn formatting_drops_stray_semicolons_but_keeps_comments() {
		assert_formats!(
			CssAtomSet::ATOMS,
			StyleSheet,
			"a{b:c;;}",
			r#"
a {
	b:c;
}
"#
		);
		assert_formats!(
			CssAtomSet::ATOMS,
			StyleSheet,
			"a{/* x */;}",
			r#"
a {
	/* x */
}
"#
		);
		assert_formats!(
			CssAtomSet::ATOMS,
			StyleSheet,
			"a{b:c;/* x */;/* y */ d:e}",
			r#"
a {
	b:c; /* x */ /* y */
	d:e}
"#
		);
		assert_formats!(
			CssAtomSet::ATOMS,
			StyleSheet,
			"@media print{/* x */;a{}}",
			r#"
@media print {
	/* x */
	a {}
}
"#
		);
	}

	#[test]
	fn formatting_keeps_unclosed_comments() {
		assert_formats!(CssAtomSet::ATOMS, StyleSheet, "/* open", "/* open");
		assert_formats!(
			CssAtomSet::ATOMS,
			StyleSheet,
			r#"
a{b:c;}
/* x */
/* open"#,
			r#"
a {
	b:c;
}
/* x */
/* open"#
		);
	}

	#[test]
	fn statement_at_rule_keeps_comment_before_stray_closer() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@layer a/**/ }", "@layer a/**/ }");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@import \"s\"/**/ }", "@import \"s\"/**/ }");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@charset \"a\"/**/\n}", "@charset \"a\"/**/\n}");
	}

	#[test]
	fn statement_at_rule_keeps_whitespace_before_block_closer() {
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "@media a{@layer\n}");
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "@layer{@layer a, b }");
	}

	#[test]
	fn curly_block_in_media_feature_value_closes_at_paren() {
		assert_parse_recovers!(
			CssAtomSet::ATOMS,
			StyleSheet,
			"@media(min-width:{){i, j{",
			"@media(min-width:{}){i,j{}}"
		);
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@media(width:[){i, j{", "@media(width:[]){i,j{}}");
	}

	#[test]
	fn curly_block_in_supports_feature_value_closes_at_paren() {
		assert_parse_recovers!(
			CssAtomSet::ATOMS,
			StyleSheet,
			"@supports(display:{){i, j{",
			"@supports(display:{}){i,j{}}"
		);
	}

	#[test]
	fn top_level_bad_tokens_keep_tokens() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "url(e %);", "url(e %);");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "\"a\nb{}", "\"a\nb{}");
	}

	#[test]
	fn top_level_stray_semicolon_keeps_tokens() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, ";", ";");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{};b{}", "a{};b{}");
	}

	#[test]
	fn unknown_declaration_value_stops_at_block() {
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "@media x{b:{}b:{}}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{foo:{x} y}", "a{foo:{x} y}");
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "a{foo:bar baz;color:red}");
	}

	#[test]
	fn comment_splitting_bad_declaration_name_is_kept() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{-/**/x:1;b:2}", "a{-/**/x:1;b:2}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{--\\66/**/o:1;c:2}", "a{--\\66/**/o:1;c:2}");
	}

	#[test]
	fn cdo_cdc_keep_tokens() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "-->", "-->");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "<!--a{}-->", "<!--a{}-->");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{<!--color:red}", "a{<!--color:red}");
	}

	#[test]
	fn stray_tokens_in_block_keep_tokens() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{color:red;)}", "a{color:red;)}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{);color:red}", "a{);color:red}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{]color:red}", "a{]color:red}");
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "a{;;color:red}");
	}

	#[test]
	fn stray_tokens_in_unknown_rule_block_keep_tokens() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "(){;\n", "(){;\n}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "(){);a:b}", "(){);a:b}");
	}

	#[test]
	fn trailing_comment_after_bad_rule_keeps_tokens() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "]*/*", "]*/*");
	}

	#[test]
	fn comment_in_bad_import_prelude_is_kept() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@import \"x\" a /**/ b;", "@import \"x\" a /**/ b;");
	}

	#[test]
	fn comment_in_bad_statement_prelude_is_kept() {
		assert_parse_recovers!(
			CssAtomSet::ATOMS,
			StyleSheet,
			"@namespace x \"y\" /**/ z;",
			"@namespace x \"y\" /**/ z;"
		);
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@layer a /**/ b;", "@layer a /**/ b;");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@layer a /**/ ,;", "@layer a /**/ ,;");
		assert_parse_recovers!(
			CssAtomSet::ATOMS,
			StyleSheet,
			"@custom-media --a a /**/ b c;",
			"@custom-media --a a /**/ b c;"
		);
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@charset \"a\" /**/ b;", "@charset \"a\" /**/ b;");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@charset \"a\" /**/ b;a{}", "@charset \"a\" /**/ b;a{}");
	}

	#[test]
	fn charset_without_semicolon_keeps_next_token() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@charset \"UTF-8\"a\u{7};", "@charset \"UTF-8\"a\u{7};");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "@charset \"UTF-8\"\0;", "@charset \"UTF-8\"\0;");
		assert_parse_recovers!(
			CssAtomSet::ATOMS,
			StyleSheet,
			"@charset \"UTF-8\"\0\u{7};",
			"@charset \"UTF-8\"\0\u{7};"
		);
	}

	#[test]
	fn a_curly_after_a_declaration_ends_keeps_the_declaration() {
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "a{top:1px}{}", |sheet| {
			let Some(Rule::Style(style)) = sheet.rules.first() else { panic!("{:?}", sheet.rules) };
			assert_eq!(style.rule.block.declarations.len(), 1);
		});
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "a{top:1px;{}}", |sheet| {
			let Some(Rule::Style(style)) = sheet.rules.first() else { panic!("{:?}", sheet.rules) };
			assert_eq!(style.rule.block.declarations.len(), 1);
		});
	}

	#[test]
	fn missing_close_curly_recovers() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{color:red", "a{color:red}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{color:red;", "a{color:red;}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{b{color:red", "a{b{color:red}}");
		assert_parse_recovers!(
			CssAtomSet::ATOMS,
			StyleSheet,
			"@media screen{a{color:red",
			"@media screen{a{color:red}}"
		);
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{color:rgb(1 2 3", "a{color:rgb(1 2 3)}");
	}

	#[test]
	fn inserted_closers_follow_unclosed_tokens() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{b:\"c", "a{b:\"c\"}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{b:f('c", "a{b:f('c')}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{b:url(c", "a{b:url(c)}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{b:c/*d", "a{b:c/*d*/}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{b:c\\", "a{b:c\\\u{FFFD}}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{b:\"c\\", "a{b:\"c\\\n\"}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{b:url(/(t", "a{b:url(/(t)}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, ":not(.a,b\\", ":not(.a,b\\\u{FFFD})");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{b:url(/(c\\", "a{b:url(/(c\\\u{FFFD})}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{b:url(a a\\)", "a{b:url(a a\\))}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{b:url(a a\\\\)", "a{b:url(a a\\\\)}");
	}

	#[test]
	fn curly_inside_unclosed_is_keeps_repair_stable() {
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a:is(, {){}", "a:is(, {}){}");
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "a:is(, {}){}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a:is(,{){}", "a:is(,{}){}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{b:calc(]{)", "a{b:calc()]{)}}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{b:calc()]{)}}", "a{b:calc()]{)}}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{b:calc()]{})}", "a{b:calc()]{})}");
	}

	#[test]
	fn span_of_deeply_nested_rules_does_not_rewalk_each_level() {
		use css_lexer::Lexer;
		use css_parse::{Arena, Parser, ToCursors};
		let depth = 64;
		let source = format!("{}{}", "a{b:c;".repeat(depth), "d:e}".repeat(depth));
		let alloc = Arena::new();
		let lexer = Lexer::new(&CssAtomSet::ATOMS, &source);
		let result = Parser::new(&alloc, &source, lexer).parse_entirely::<StyleSheet>();
		let sheet = result.output.expect("sheet");
		assert_eq!(sheet.to_span(&result.tokens).len() as usize, source.len());
	}

	#[test]
	fn missing_value_keeps_declaration() {
		use crate::{Rule, StyleValue, Value};
		use css_lexer::Lexer;
		use css_parse::{Arena, Parser, ToCursors};
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{color:", "a{color:}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{color:fnord}", "a{color:fnord}");
		assert_parse_recovers!(CssAtomSet::ATOMS, StyleSheet, "a{color:fnord;width:1px}", "a{color:fnord;width:1px}");

		let input = "a{color:";
		let alloc = Arena::new();
		let lexer = Lexer::new(&CssAtomSet::ATOMS, input);
		let mut p = Parser::new(&alloc, input, lexer);
		let result = p.parse_entirely::<StyleSheet>();
		let sheet = result.output.expect("sheet");
		let Rule::Style(rule) = &sheet.rules[0] else { panic!("expected style rule") };
		let decl = &rule.rule.block.declarations[0];
		let StyleValue::Color(color) = &decl.value else { panic!("expected color, got {:?}", decl.value) };
		assert!(matches!(color.0, Value::Bad(_)));
		let end = css_lexer::SourceOffset(8);
		assert_eq!(color.0.to_span(&result.tokens), css_lexer::Span::new(end, end));
	}

	#[test]
	fn bad_value_stops_at_semicolon() {
		use crate::Rule;
		use css_lexer::Lexer;
		use css_parse::{Arena, Parser};
		let input = "a{color:fnord;width:1px}";
		let alloc = Arena::new();
		let lexer = Lexer::new(&CssAtomSet::ATOMS, input);
		let mut p = Parser::new(&alloc, input, lexer);
		let sheet = p.parse_entirely::<StyleSheet>().output.expect("sheet");
		let Rule::Style(rule) = &sheet.rules[0] else { panic!("expected style rule") };
		assert_eq!(rule.rule.block.declarations.len(), 2);
	}

	#[test]
	fn unknown_at_rule_ends_at_semicolon_or_block() {
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "@foo bar;@media screen{}", |sheet| {
			assert!(matches!(sheet.rules[..], [Rule::UnknownAt(_), Rule::Media(_)]))
		});
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "@foo bar{baz}@media screen{}", |sheet| {
			assert!(matches!(sheet.rules[..], [Rule::UnknownAt(_), Rule::Media(_)]))
		});
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "a{@foo bar;color:red}", |sheet| {
			assert!(matches!(sheet.rules[..], [Rule::Style(_)]))
		});
	}

	#[test]
	fn unknown_qualified_rule_parses_nested_rules() {
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, "{{{width:;}}}");
		assert_parse!(CssAtomSet::ATOMS, StyleSheet, ".c{{{color:red}}}", |sheet| {
			let [Rule::Style(style)] = &sheet.rules[..] else { panic!("expected style rule") };
			let [NestedGroupRule::Unknown(outer)] = &style.rule.block.rules[..] else {
				panic!("expected unknown rule")
			};
			let [NestedGroupRule::Unknown(inner)] = &outer.0.block.rules[..] else { panic!("expected unknown rule") };
			assert!(matches!(&inner.0.block.declarations[..], [decl] if matches!(decl.value, StyleValue::Color(_))));
		});
	}

	#[test]
	#[cfg(feature = "visitable")]
	fn unknown_qualified_rule_visits_children() {
		crate::assert_visits!(
			".c{{{color:red}}}",
			StyleSheet,
			StyleRule,
			SelectorList,
			CompoundSelector,
			Class,
			UnknownQualifiedRule,
			ComponentValues,
			UnknownQualifiedRule,
			ComponentValues,
			StyleValue,
			ColorStyleValue,
			Color
		);
	}
}
