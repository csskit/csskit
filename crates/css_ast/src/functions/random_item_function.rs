use super::prelude::*;
use crate::{RandomKey, Unresolved, Value};
use css_parse::{
	ComponentValue, ComponentValues,
	token_macros::{LeftCurly, RightCurly},
};

/// random-item() function: substitutes one item of a list, chosen at random.
///
/// <https://drafts.csswg.org/css-values-5/#random-item>
///
/// ```text,ignore
/// <random-item()> = random-item( <random-key> , [ <declaration-value>? ]# )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, ToSpan, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, substitutions = RandomItem, node_kinds = Function)]
pub struct RandomItemFunction<'a, V> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	#[atom(CssAtomSet::RandomItem)]
	pub name: Function,
	pub key: RandomKeyArgument<'a>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub comma: Comma,
	pub items: CommaSeparated<'a, RandomItem<'a, V>>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// The `<random-key>` argument of a [`RandomItemFunction`] or [`RandomFunction`](crate::RandomFunction), which must
/// not be empty.
#[node]
#[derive(Peek, ToCursors, ToSpan, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(children))]
#[derive(csskit_derives::NodeWithMetadata)]
pub struct RandomKeyArgument<'a>(pub RandomItemValue<'a, Value<'a, RandomKey<'a>>>);

impl<'a> Parse<'a> for RandomKeyArgument<'a> {
	fn parse<I>(p: &mut Parser<'a, I>) -> ParserResult<Self>
	where
		I: Iterator<Item = Cursor> + Clone,
	{
		let start = p.peek_n(1);
		let value = p.parse::<RandomItemValue<Value<RandomKey>>>()?;
		if let RandomItemValue::Block(block) = &value
			&& block.value.tokens.values.iter().all(|value| matches!(value, ComponentValue::Whitespace(_)))
		{
			return Err(Diagnostic::new(start, Diagnostic::unexpected));
		}
		Ok(Self(value))
	}
}

/// A single item of a [`RandomItemFunction`], which may be empty.
#[node]
#[derive(Parse, ToCursors, ToSpan, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(children))]
#[derive(csskit_derives::NodeWithMetadata)]
pub struct RandomItem<'a, V>(pub Option<RandomItemValue<'a, V>>);

impl<'a, V> Peek<'a> for RandomItem<'a, V> {
	fn peek<I>(_: &Parser<'a, I>, _: Cursor) -> bool
	where
		I: Iterator<Item = Cursor> + Clone,
	{
		true
	}
}

/// An argument of a [`RandomItemFunction`], either bare or wrapped in `{}`, which lets it contain commas.
///
/// Any `<declaration-value>` is valid here, so an argument which isn't a `V` is kept as `Unresolved`.
#[node]
#[derive(ToCursors, ToSpan, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(children))]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum RandomItemValue<'a, V> {
	Value(V),
	#[cfg_attr(feature = "visitable", visit(skip))]
	Block(Box<'a, RandomItemBlock<'a>>),
	#[cfg_attr(feature = "visitable", visit(skip))]
	Unresolved(Box<'a, Unresolved<'a>>),
}

impl<'a, V> Peek<'a> for RandomItemValue<'a, V> {
	fn peek<I>(p: &Parser<'a, I>, c: Cursor) -> bool
	where
		I: Iterator<Item = Cursor> + Clone,
	{
		c != Kind::Comma && c != Kind::Semicolon && ComponentValues::peek(p, c)
	}
}

impl<'a, V: Parse<'a> + Peek<'a>> Parse<'a> for RandomItemValue<'a, V> {
	fn parse<I>(p: &mut Parser<'a, I>) -> ParserResult<Self>
	where
		I: Iterator<Item = Cursor> + Clone,
	{
		let start = p.peek_n(1);
		let is_bang =
			|value: &ComponentValue| matches!(value, ComponentValue::Delim(delim) if Cursor::from(*delim) == '!');
		if start == Kind::LeftCurly {
			let block = p.parse::<Box<RandomItemBlock>>()?;
			if block.value.tokens.values.iter().any(is_bang) {
				return Err(Diagnostic::new(start, Diagnostic::unexpected));
			}
			return Ok(Self::Block(block));
		}
		let checkpoint = p.checkpoint();
		if let Ok(Some(value)) = p.parse_if_peek::<V>()
			&& p.diagnostic_since(&checkpoint).is_none()
			&& p.peek_n(1) == KindSet::new(&[Kind::Comma, Kind::RightParen, Kind::Eof])
		{
			return Ok(Self::Value(value));
		}
		p.rewind(checkpoint);
		let stop = p.set_stop(KindSet::new(&[Kind::Comma, Kind::Semicolon, Kind::RightParen, Kind::RightCurly]));
		let value = p.parse_infallible::<Unresolved>();
		p.set_stop(stop);
		let is_curly_block = |value: &ComponentValue| matches!(value, ComponentValue::SimpleBlock(block) if Cursor::from(block.open) == Kind::LeftCurly);
		let values = &value.tokens.values;
		if values.is_empty() || values.iter().any(|value| is_bang(value) || is_curly_block(value)) {
			return Err(Diagnostic::new(start, Diagnostic::unexpected));
		}
		Ok(Self::Unresolved(Box::new_in(p.alloc(), value)))
	}
}

/// The `{}` around an argument of a [`RandomItemFunction`]. The braces are not part of the substituted value.
#[node]
#[derive(Parse, Peek, ToCursors, ToSpan, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[derive(csskit_derives::NodeWithMetadata)]
pub struct RandomItemBlock<'a> {
	#[semantic_eq(skip)]
	pub open: LeftCurly,
	pub value: Unresolved<'a>,
	#[semantic_eq(skip)]
	pub close: RightCurly,
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{CalcableValue, Length, SubstitutionKinds};
	use css_parse::{NodeWithMetadata, assert_parse, assert_parse_error, assert_peek_false};

	type RandomItemLength<'a> = RandomItemFunction<'a, CalcableValue<'a, Length>>;

	#[test]
	fn test_parses() {
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item(auto, 1px)");
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item(--x, 1px, 2em, calc(1px + 2px))");
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item(--x element-scoped, 1px, 2px)");
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item(fixed 0.5, var(--a), var(--b))");
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item(var(--key), 1px, 2px)");
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item(--x, random-item(--y, 1px, 2px), 3px)");
	}

	#[test]
	fn test_parses_empty_items() {
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item(auto,)", |node| {
			assert_eq!(node.items.len(), 1);
		});
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item(auto, 1px,)", |node| {
			assert_eq!(node.items.len(), 2);
		});
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item(auto,, 1px)", |node| {
			assert_eq!(node.items.len(), 2);
		});
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item(auto,,)", |node| {
			assert_eq!(node.items.len(), 2);
		});
	}

	#[test]
	fn test_parses_blocks() {
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item({fixed 0}, {1px, 2px}, 3px)", |node| {
			assert_eq!(node.items.len(), 2);
			assert!(matches!(node.key.0, RandomItemValue::Block(_)));
		});
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item(--x, {var(--list), 1px}, 3px)", |node| {
			assert_eq!(node.metadata().substitutions, SubstitutionKinds::RandomItem | SubstitutionKinds::Var);
		});
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item(--x, {}, 1px)", |node| {
			assert_eq!(node.items.len(), 2);
		});
	}

	#[test]
	fn test_keeps_arguments_of_other_types_unresolved() {
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item(auto, auto, 1px, 1px 2px)", |node| {
			let items: std::vec::Vec<_> = node.items.into_iter().map(|(item, _)| item.0).collect();
			assert!(matches!(
				items[..],
				[
					Some(RandomItemValue::Unresolved(_)),
					Some(RandomItemValue::Value(_)),
					Some(RandomItemValue::Unresolved(_))
				]
			));
		});
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item(foo, 1px)");
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item(fixed -0.5, 1px)");
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item(--x var(--scope), 1px)");
		assert_parse!(CssAtomSet::ATOMS, RandomItemLength, "random-item(auto, foo(a, b) var(--y))", |node| {
			assert_eq!(node.items.len(), 1);
			assert_eq!(node.metadata().substitutions, SubstitutionKinds::RandomItem | SubstitutionKinds::Var);
		});
	}

	#[test]
	fn test_errors() {
		assert_peek_false!(CssAtomSet::ATOMS, RandomItemLength, "random(1px, 2px)");
		assert_parse_error!(CssAtomSet::ATOMS, RandomItemLength, "random-item()");
		assert_parse_error!(CssAtomSet::ATOMS, RandomItemLength, "random-item(auto)");
		assert_parse_error!(CssAtomSet::ATOMS, RandomItemLength, "random-item(, 1px)");
		assert_parse_error!(CssAtomSet::ATOMS, RandomItemLength, "random-item({}, 1px)");
		assert_parse_error!(CssAtomSet::ATOMS, RandomItemLength, "random-item({ }, 1px)");
		assert_parse_error!(CssAtomSet::ATOMS, RandomItemLength, "random-item(auto, {1px} 2px)");
		assert_parse_error!(CssAtomSet::ATOMS, RandomItemLength, "random-item(auto, 1px {2px})");
		assert_parse_error!(CssAtomSet::ATOMS, RandomItemLength, "random-item(auto, red {2px})");
		assert_parse_error!(CssAtomSet::ATOMS, RandomItemLength, "random-item(auto, !)");
		assert_parse_error!(CssAtomSet::ATOMS, RandomItemLength, "random-item(auto, ;)");
		assert_parse_error!(CssAtomSet::ATOMS, RandomItemLength, "random-item(auto, {1px !x})");
	}
}
