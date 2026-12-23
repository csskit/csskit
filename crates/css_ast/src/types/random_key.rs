use super::prelude::*;
use crate::{DashedIdent, Number, NumericValue, Ranged};

/// <https://drafts.csswg.org/css-values-5/#typedef-random-key>
///
/// ```text,ignore
/// <random-key> = auto | <random-cache-key> | fixed <number [0,1]>
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, ToSpan, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum RandomKey<'a> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Auto)]
	Auto(T![Ident]),
	#[atom(CssAtomSet::Fixed)]
	Fixed(#[cfg_attr(feature = "visitable", visit(skip))] T![Ident], NumericValue<'a, Ranged<Number, 0, 1>>),
	Cache(RandomCacheKey),
}

/// <https://drafts.csswg.org/css-values-5/#typedef-random-cache-key>
///
/// ```text,ignore
/// <random-cache-key> = <dashed-ident> || element-scoped
///                      || [ property-scoped | property-index-scoped | <random-ua-ident> ]
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, ToSpan, SemanticEq, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[parse(one_must_occur)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
pub struct RandomCacheKey {
	pub name: Option<DashedIdent>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::ElementScoped)]
	pub element_scoped: Option<T![Ident]>,
	pub property: Option<RandomPropertyScope>,
}

/// The part of a [`RandomCacheKey`] which ties it to a property.
///
/// ```text,ignore
/// property-scoped | property-index-scoped | <random-ua-ident>
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, ToSpan, SemanticEq, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(skip))]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum RandomPropertyScope {
	#[atom(CssAtomSet::PropertyScoped)]
	PropertyScoped(T![Ident]),
	#[atom(CssAtomSet::PropertyIndexScoped)]
	PropertyIndexScoped(T![Ident]),
	UaIdent(RandomUaIdent),
}

/// <https://drafts.csswg.org/css-values-5/#typedef-random-ua-ident>
///
/// A `<custom-ident>` which starts with `ua-`. User agents generate these in computed values.
#[node]
#[derive(IntoCursor, ToCursors, ToSpan, SemanticEq, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(skip))]
#[derive(csskit_derives::NodeWithMetadata)]
pub struct RandomUaIdent(T![Ident]);

impl<'a> Peek<'a> for RandomUaIdent {
	const PEEK_KINDSET: KindSet = KindSet::new(&[Kind::Ident]);

	fn peek<I>(p: &Parser<'a, I>, c: Cursor) -> bool
	where
		I: Iterator<Item = Cursor> + Clone,
	{
		<T![Ident]>::peek(p, c) && p.to_source_cursor(c).parse(p.alloc()).starts_with("ua-")
	}
}

impl<'a> Parse<'a> for RandomUaIdent {
	fn parse<I>(p: &mut Parser<'a, I>) -> ParserResult<Self>
	where
		I: Iterator<Item = Cursor> + Clone,
	{
		let c = p.peek_n(1);
		if !Self::peek(p, c) {
			return Err(Diagnostic::new(c, Diagnostic::unexpected_ident));
		}
		p.parse::<T![Ident]>().map(Self)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use css_parse::{assert_parse, assert_parse_error, assert_peek_false};

	#[test]
	fn test_parses() {
		assert_parse!(CssAtomSet::ATOMS, RandomKey, "auto", RandomKey::Auto(_));
		assert_parse!(CssAtomSet::ATOMS, RandomKey, "fixed 0", RandomKey::Fixed(..));
		assert_parse!(CssAtomSet::ATOMS, RandomKey, "fixed 0.5", RandomKey::Fixed(..));
		assert_parse!(CssAtomSet::ATOMS, RandomKey, "fixed 1", RandomKey::Fixed(..));
		assert_parse!(CssAtomSet::ATOMS, RandomKey, "fixed calc(2 / 4)", RandomKey::Fixed(..));
		assert_parse!(CssAtomSet::ATOMS, RandomKey, "--foo", RandomKey::Cache(_));
		assert_parse!(CssAtomSet::ATOMS, RandomKey, "element-scoped", RandomKey::Cache(_));
		assert_parse!(CssAtomSet::ATOMS, RandomKey, "property-scoped", RandomKey::Cache(_));
		assert_parse!(CssAtomSet::ATOMS, RandomKey, "property-index-scoped", RandomKey::Cache(_));
		assert_parse!(CssAtomSet::ATOMS, RandomKey, "ua-width-1", RandomKey::Cache(_));
		assert_parse!(CssAtomSet::ATOMS, RandomKey, "\\75 a-width-1", RandomKey::Cache(_));
	}

	#[test]
	fn test_parses_cache_key_in_any_order() {
		assert_parse!(CssAtomSet::ATOMS, RandomKey, "--foo element-scoped property-scoped");
		assert_parse!(CssAtomSet::ATOMS, RandomKey, "property-index-scoped --foo element-scoped");
		assert_parse!(CssAtomSet::ATOMS, RandomKey, "element-scoped ua-height-1 --foo");
	}

	#[test]
	fn test_errors() {
		assert_peek_false!(CssAtomSet::ATOMS, RandomKey, "foo");
		assert_peek_false!(CssAtomSet::ATOMS, RandomKey, "uawidth");
		assert_peek_false!(CssAtomSet::ATOMS, RandomKey, "UA-width");
		assert_parse_error!(CssAtomSet::ATOMS, RandomKey, "fixed");
		assert_parse_error!(CssAtomSet::ATOMS, RandomKey, "fixed -1");
		assert_parse_error!(CssAtomSet::ATOMS, RandomKey, "fixed 1.5");
		assert_parse_error!(CssAtomSet::ATOMS, RandomKey, "fixed 50%");
		assert_parse_error!(CssAtomSet::ATOMS, RandomKey, "fixed 0.5 --foo");
		assert_parse_error!(CssAtomSet::ATOMS, RandomKey, "auto --foo");
		assert_parse_error!(CssAtomSet::ATOMS, RandomKey, "--foo --bar");
		assert_parse_error!(CssAtomSet::ATOMS, RandomKey, "element-scoped foo");
		assert_parse_error!(CssAtomSet::ATOMS, RandomKey, "element-scoped --foo element-scoped");
		assert_parse_error!(CssAtomSet::ATOMS, RandomKey, "property-scoped property-index-scoped");
		assert_parse_error!(CssAtomSet::ATOMS, RandomKey, "property-scoped ua-width-1");
	}
}
