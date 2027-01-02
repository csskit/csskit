use super::prelude::*;
use crate::Percentage;
#[cfg(feature = "visitable")]
use crate::visit::{NodeId, QueryableNode};
use css_parse::{BadDeclaration, Box, RuleVariants, UnknownRuleBlock};

/// <https://drafts.csswg.org/css-animations/#at-ruledef-keyframes>
#[node]
#[derive(Peek, Parse, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit, queryable(skip))]
#[cfg_attr(feature = "css_feature_data", derive(::csskit_derives::ToCSSFeature), css_feature("css.at-rules.keyframes"))]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(node_kinds = AtRule, used_at_rules = Keyframes, property_kinds = Name)]
pub struct KeyframesRule<'a> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Keyframes)]
	pub name: T![AtKeyword],
	pub prelude: KeyframesName,
	#[metadata(block)]
	pub block: KeyframesRuleBlock<'a>,
}

#[cfg(feature = "visitable")]
impl<'a> QueryableNode for KeyframesRule<'a> {
	const NODE_ID: NodeId = NodeId::KeyframesRule;

	fn get_property(&self, kind: PropertyKind, tokens: &Tokens) -> Option<Cursor> {
		match kind {
			PropertyKind::Name => Some(self.prelude.cursor(tokens)),
			_ => None,
		}
	}
}

#[node]
#[derive(Peek, ToCursors, SemanticEq, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(self))]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum KeyframesName {
	Ident(T![Ident]),
	String(T![String]),
}

impl KeyframesName {
	fn invalid_ident(atom: CssAtomSet) -> bool {
		matches!(atom, CssAtomSet::Default | CssAtomSet::Initial | CssAtomSet::Unset | CssAtomSet::None)
	}

	#[cfg(feature = "visitable")]
	pub(crate) fn cursor(&self, tokens: &Tokens) -> Cursor {
		match self {
			Self::Ident(ident) => tokens.cursor((*ident).into()),
			Self::String(string) => (*string).into(),
		}
	}
}

// Must use Parse rather than Build so ReservedKeyframeName errors can be emitted
impl<'a> Parse<'a> for KeyframesName {
	fn parse(p: &mut Parser<'a>) -> ParserResult<Self> {
		if p.peek::<T![String]>() {
			return Ok(Self::String(p.parse::<T![String]>()?));
		}
		let ident = p.parse::<T![Ident]>()?;
		let c = p.cursor(ident);
		if KeyframesName::invalid_ident(p.to_atom::<CssAtomSet>(c)) {
			Err(Diagnostic::new(c, Diagnostic::reserved_keyframe_name))?
		}
		Ok(Self::Ident(ident))
	}
}

#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
pub struct KeyframesRuleBlock<'a>(pub RuleList<'a, Keyframe<'a>, CssMetadata>);

#[node]
#[derive(Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
pub enum Keyframe<'a> {
	Keyframe(
		QualifiedRule<
			'a,
			KeyframeSelectors<'a>,
			StyleValue<'a>,
			UnknownRuleBlock<'a, StyleValue<'a>, CssMetadata>,
			CssMetadata,
		>,
	),
	#[peek(skip)]
	BadDeclaration(Box<'a, BadDeclaration<'a>>),
}

impl<'a> NodeWithMetadata<CssMetadata> for Keyframe<'a> {
	fn metadata(&self) -> CssMetadata {
		match self {
			Self::Keyframe(rule) => rule.metadata(),
			Self::BadDeclaration(_) => CssMetadata::default(),
		}
	}
}

impl<'a> RuleVariants<'a> for Keyframe<'a> {
	type DeclarationValue = StyleValue<'a>;
	type Metadata = CssMetadata;

	fn parse_qualified_rule(p: &mut Parser<'a>, _name: Cursor) -> ParserResult<Self> {
		p.parse().map(Self::Keyframe)
	}

	fn bad_declaration(declaration: Box<'a, BadDeclaration<'a>>) -> Option<Self> {
		Some(Self::BadDeclaration(declaration))
	}
}

impl<'a> Parse<'a> for Keyframe<'a> {
	fn parse(p: &mut Parser<'a>) -> ParserResult<Self> {
		Self::parse_rule_variants(p)
	}
}

#[node]
#[derive(Peek, Parse, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(children))]
pub struct KeyframeSelectors<'a>(pub CommaSeparated<'a, KeyframeSelector>);

#[node]
#[derive(Peek, Parse, ToCursors, SemanticEq, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(self))]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum KeyframeSelector {
	#[atom(CssAtomSet::From)]
	From(T![Ident]),
	#[atom(CssAtomSet::To)]
	To(T![Ident]),
	Percent(Percentage),
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::CssAtomSet;
	use css_parse::{assert_parse, assert_parse_recovers};

	#[test]
	fn test_writes() {
		assert_parse!(CssAtomSet::ATOMS, KeyframesRule, "@keyframes foo{}");
		assert_parse!(CssAtomSet::ATOMS, KeyframesRule, "@keyframes\"include\"{}");
		assert_parse!(CssAtomSet::ATOMS, KeyframesRule, "@keyframes spin{0%{rotate:0deg}100%{rotate:360deg}}");
		assert_parse!(CssAtomSet::ATOMS, KeyframesRule, "@keyframes spin{from,0%{rotate:0deg}to,100%{rotate:360deg}}");
		assert_parse!(CssAtomSet::ATOMS, KeyframesRule, "@keyframes spin{to{rotate:360deg}}");
		assert_parse!(
			CssAtomSet::ATOMS,
			KeyframesRule,
			"@keyframes x{to{animation-timing-function:cubic-bezier(0,0,0.2,1)}}"
		);
	}

	#[test]
	fn bad_declaration_in_keyframe_keeps_tokens() {
		assert_parse_recovers!(CssAtomSet::ATOMS, KeyframesRule, "@keyframes x{to{a(}}", "@keyframes x{to{a()}}");
		assert_parse!(CssAtomSet::ATOMS, KeyframesRule, "@keyframes x{to{.b:0;}}");
	}

	#[test]
	fn stray_semicolon_in_keyframes_kept() {
		assert_parse!(CssAtomSet::ATOMS, KeyframesRule, "@keyframes x{;0%{}}");
		assert_parse!(CssAtomSet::ATOMS, KeyframesRule, "@keyframes x{0%{a:b};}");
		assert_parse!(CssAtomSet::ATOMS, KeyframesRule, "@keyframes x{/**/;0%{}}");
	}

	#[test]
	fn comment_after_stray_in_keyframes_kept() {
		assert_parse_recovers!(CssAtomSet::ATOMS, KeyframesRule, "@keyframes x{)/**/to{}}", "@keyframes x{)/**/to{}}");
	}

	#[test]
	fn comment_after_bad_declaration_in_keyframes_kept() {
		assert_parse_recovers!(CssAtomSet::ATOMS, KeyframesRule, "@keyframes k{b:] /**/ }", "@keyframes k{b:] /**/ }");
	}
}
