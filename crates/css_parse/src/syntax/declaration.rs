use super::prelude::*;
use crate::{BangImportant, Box, token_macros};
use std::marker::PhantomData;

/// This is a generic type that can be used for AST nodes representing a [Declaration][1], aka "property". This is
/// defined as:
///
/// ```md
/// <property-id>
///  │├─ <ident> ─┤│
///
/// <declaration>
///  │├─ <property-id> ─ ":" ─ <V> ──╮─────────────────────────────╭──╮───────╭┤│
///                                  ╰─ "!" ─ <ident "important"> ─╯  ╰─ ";" ─╯
/// ```
///
/// An ident is parsed first, as the property name, followed by a `:`. After this the given `<V>` will be parsed as the
/// style value. Parsing may continue to a `!important`, or the optional trailing semi `;`, if either are present.
/// A second `!important` is preserved for legacy browser compatibility.
///
/// The grammar of `<V>` isn't defined here - it'll be dependant on the property name. Consequently, `<V>` must
/// implement the [DeclarationValue] trait, which must provide the
/// `parse_declaration_value(&mut Parser<'a>, Cursor) -> Result<Self>` method - the [Cursor] given to said method
/// represents the Ident of the property name, so it can be reasoned about in order to dispatch to the right
/// declaration value parsing step.
///
/// [1]: https://drafts.csswg.org/css-syntax-3/#consume-a-declaration
#[node]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
pub struct Declaration<'a, V, M>
where
	V: DeclarationValue<'a, M>,
	M: NodeMetadata,
{
	pub name: token_macros::Ident,
	pub colon: token_macros::Colon,
	pub value: V,
	pub important: Option<Box<'a, DeclarationImportance>>,
	pub semicolon: Option<token_macros::Semicolon>,
	#[cfg_attr(feature = "serde", serde(skip))]
	_phantom: PhantomData<(&'a (), M)>,
}

/// The `!important` suffix of a declaration, including the legacy form with two flags.
/// Serialization retains the original `BangImportant` object for one flag and uses an array for two.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde(untagged))]
pub enum DeclarationImportance {
	Single(BangImportant),
	Duplicate([BangImportant; 2]),
}

impl DeclarationImportance {
	/// The flags in source order.
	pub fn flags(&self) -> &[BangImportant] {
		match self {
			Self::Single(flag) => std::slice::from_ref(flag),
			Self::Duplicate(flags) => flags,
		}
	}
}

impl ToCursors for DeclarationImportance {
	fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
		for flag in self.flags() {
			flag.to_cursors(s);
		}
	}
}

impl SemanticEq for DeclarationImportance {
	fn semantic_eq(&self, other: &Self, _tokens: &Tokens, _source_text: &str) -> bool {
		self.flags().len() == other.flags().len()
	}
}

impl<'a, V, M> Declaration<'a, V, M>
where
	V: DeclarationValue<'a, M>,
	M: NodeMetadata,
{
	pub fn is_unknown(&self) -> bool {
		self.value.is_unknown()
	}

	/// Whether the declaration uses the legacy two-flag suffix.
	pub fn has_duplicate_important(&self) -> bool {
		matches!(self.important.as_deref(), Some(DeclarationImportance::Duplicate(_)))
	}
}

impl<'a, V, M> NodeWithMetadata<M> for Declaration<'a, V, M>
where
	V: DeclarationValue<'a, M>,
	M: NodeMetadata,
{
	fn self_metadata(&self) -> M {
		V::declaration_self_metadata(self)
	}

	fn metadata(&self) -> M {
		V::declaration_metadata(self)
	}
}

impl<'a, V, M> Peek<'a> for Declaration<'a, V, M>
where
	V: DeclarationValue<'a, M>,
	M: NodeMetadata,
{
	const PEEK_KINDSET: KindSet = KindSet::new(&[Kind::Ident]);

	#[inline]
	fn peek(p: &Parser<'a>, c: Cursor) -> bool {
		// A declaration must be an Ident followed by a Colon (with any number of whitespace inbetween). If that is not the
		// case then it definitely cannot be parsed as a Declaration.
		//
		// https://drafts.csswg.org/css-syntax-3/#consume-a-blocks-contents
		// ... "If the next non-whitespace token isn’t a <colon-token>, you can similarly immediately stop parsing as a
		// declaration." ... "(That is, font+ ... is guaranteed to not be a property"...
		if c != Kind::Ident || p.peek_n(2) != Kind::Colon {
			return false;
		}

		// https://drafts.csswg.org/css-syntax-3/#consume-a-blocks-contents
		// ... "If the first two non-whitespace tokens are a custom property name and a colon, it’s definitely a custom
		// property and won’t ever produce a valid rule" ... "(That is, --foo:hover {...} is guaranteed to be a custom
		// property, not a rule.)".
		if c.token().is_dashed_ident() {
			return true;
		}

		// If the third token is a `Colon` then it's likely a Pseudo Element selector. Colons are not valid value tokens
		// inside of a declaration at current, however this is _technically_ a non-standard affordance that may be removed
		// in future.
		let third = p.peek_n(3);
		if third == Kind::Colon {
			return false;
		}

		// https://drafts.csswg.org/css-syntax-3/#consume-a-blocks-contents
		// ... "If the first three non-whitespace tokens are a valid property name, a colon, and anything other than a
		// <{-token>, and then while parsing the declaration's value you encounter a <{-token>, you can immediately stop
		// parsing as a declaration and reparse as a rule instead.
		// (That is, font:bar {... is guaranteed to be an invalid property.)"
		const END: KindSet = KindSet::RIGHT_CURLY_OR_SEMICOLON;
		let fourth = p.peek_n(4);
		let fourth_is_end = fourth == END && third != Kind::LeftCurly;
		let fifth_is_in_function = fourth == Kind::Function || third == Kind::Function && fourth != Kind::RightParen;
		if third != END
			&& (fourth == Kind::LeftCurly && third != Kind::Function
				|| !fourth_is_end && p.peek_n(5) == Kind::LeftCurly && !fifth_is_in_function)
		{
			return false;
		}

		// All early checks have been exhausted, so the next step is to parse the Declaration to see if it is valid.
		true
	}
}

impl<'a, V, M> Parse<'a> for Declaration<'a, V, M>
where
	V: DeclarationValue<'a, M>,
	M: NodeMetadata,
{
	fn parse(p: &mut Parser<'a>) -> Result<Self> {
		let name = p.parse::<T![Ident]>()?;
		let colon = p.parse::<T![:]>()?;
		let c = p.cursor(name);
		let checkpoint = p.checkpoint();
		let stop = p.set_stop(KindSet::RIGHT_CURLY_SEMICOLON_OR_RIGHT_PAREN);
		let value = <V>::parse_declaration_value(p, c);
		p.set_stop(stop);
		let mut value = value?;
		let mut important = match p.parse_if_peek::<BangImportant>()? {
			Some(first) => Some(match p.parse_if_peek::<BangImportant>()? {
				Some(second) => DeclarationImportance::Duplicate([first, second]),
				None => DeclarationImportance::Single(first),
			}),
			None => None,
		};
		if !(p.next_is_stop() || p.peek_n(1) == KindSet::RIGHT_CURLY_SEMICOLON_OR_RIGHT_PAREN.add(Kind::Eof)) {
			p.rewind(checkpoint);
			value = <V>::parse_unknown_declaration_value(p, c)?;
			important = p.parse_if_peek::<BangImportant>()?.map(DeclarationImportance::Single);
		}
		let important = important.map(|flags| Box::new_in(p.alloc(), flags));
		let semicolon = p.parse_if_peek::<T![;]>()?;
		Ok(Self { name, colon, value, important, semicolon, _phantom: PhantomData })
	}
}

impl<'a, V, M> ToCursors for Declaration<'a, V, M>
where
	V: DeclarationValue<'a, M> + ToCursors,
	M: NodeMetadata,
{
	fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
		ToCursors::to_cursors(&self.name, s);
		ToCursors::to_cursors(&self.colon, s);
		ToCursors::to_cursors(&self.value, s);
		ToCursors::to_cursors(&self.important, s);
		ToCursors::to_cursors(&self.semicolon, s);
	}
}

impl<'a, V, M> SemanticEq for Declaration<'a, V, M>
where
	V: DeclarationValue<'a, M>,
	M: NodeMetadata,
{
	fn semantic_eq(&self, other: &Self, tokens: &Tokens, source_text: &str) -> bool {
		// Semicolon is not semantically relevant!
		self.name.semantic_eq(&other.name, tokens, source_text)
			&& self.value.semantic_eq(&other.value, tokens, source_text)
			&& self.important.semantic_eq(&other.important, tokens, source_text)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::test_helpers::*;
	use crate::{Arena, EmptyAtomSet, SemanticEq};

	#[derive(Debug)]
	struct Decl(T![Ident]);

	impl<M: NodeMetadata> NodeWithMetadata<M> for Decl {
		fn metadata(&self) -> M {
			M::default()
		}
	}

	impl<'a, M: NodeMetadata> DeclarationValue<'a, M> for Decl {
		fn parse_specified_declaration_value(p: &mut Parser<'a>, _name: Cursor) -> Result<Self> {
			p.parse::<T![Ident]>().map(Self)
		}
	}

	impl ToCursors for Decl {
		fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
			s.append(self.0.into())
		}
	}

	impl SemanticEq for Decl {
		fn semantic_eq(&self, other: &Self, tokens: &Tokens, source_text: &str) -> bool {
			self.0.semantic_eq(&other.0, tokens, source_text)
		}
	}

	#[test]
	fn test_writes() {
		assert_parse!(EmptyAtomSet::ATOMS, Declaration<Decl, ()>, "color:black;");
	}

	#[test]
	fn parses_duplicate_important_at_eof() {
		assert_parse!(
			EmptyAtomSet::ATOMS,
			Declaration<Decl, ()>,
			"color:black !important !important",
			|node| {
				assert!(node.has_duplicate_important());
				assert!(node.semicolon.is_none());
			}
		);
	}

	#[test]
	fn leaves_the_configured_stop_token_unconsumed() {
		let source = "color:black!important!important,";
		let alloc = Arena::new();
		let lexer = css_lexer::Lexer::new(&EmptyAtomSet::ATOMS, source);
		let mut parser = Parser::new(&alloc, source, lexer);
		parser.set_stop(KindSet::new(&[Kind::Comma]));

		let declaration = parser.parse::<Declaration<Decl, ()>>().unwrap();
		assert!(declaration.has_duplicate_important());
		assert_eq!(parser.peek_n(1), Kind::Comma);
	}

	#[test]
	fn rejects_garbage_after_duplicate_important_without_unknown_fallback() {
		let source = "color:black!important!important !foo;";
		let alloc = Arena::new();
		let lexer = css_lexer::Lexer::new(&EmptyAtomSet::ATOMS, source);
		let mut parser = Parser::new(&alloc, source, lexer);

		assert!(parser.parse::<Declaration<Decl, ()>>().is_err());
	}

	#[test]
	fn peeks_curly_blocks_inside_functions_as_declarations() {
		for (source, expected) in [
			("color:foo({x})", true),
			("color:foo({x},y)", true),
			("color:foo(a {x})", true),
			("color:bar foo({x})", true),
			("a:hover {}", false),
			("a:hover b {}", false),
			("a:is() {}", false),
		] {
			let alloc = Arena::new();
			let lexer = css_lexer::Lexer::new(&EmptyAtomSet::ATOMS, source);
			let parser = Parser::new(&alloc, source, lexer);
			assert_eq!(parser.peek::<Declaration<Decl, ()>>(), expected, "{source}");
		}
	}

	macro_rules! assert_peeks_declaration {
		($source: literal, $expected: literal) => {
			let alloc = Arena::new();
			let lexer = css_lexer::Lexer::new(&EmptyAtomSet::ATOMS, $source);
			let parser = Parser::new(&alloc, $source, lexer);
			assert_eq!(parser.peek::<Declaration<Decl, ()>>(), $expected, "{:?}", $source);
		};
	}

	#[test]
	fn peeks_past_a_curly_after_the_end_of_a_declaration() {
		assert_peeks_declaration!("color:black}{", true);
		assert_peeks_declaration!("color:black;{", true);
		assert_peeks_declaration!("color:}{", true);
		assert_peeks_declaration!("color:;a{", true);
		assert_peeks_declaration!("color:black{", false);
		assert_peeks_declaration!("color:black a{", false);
		assert_peeks_declaration!("color:{}{", false);
		assert_peeks_declaration!("color:{;{", false);
	}
}
