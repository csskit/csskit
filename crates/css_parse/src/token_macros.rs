use crate::{Cursor, CursorSink, Kind, KindSet, Parse, Parser, Peek, Result, ToNormalisedValue, ToNumberValue};

macro_rules! cursor_wrapped {
	($ident:ident) => {
		impl $crate::ToCursors for $ident {
			fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
				s.append((*self).into());
			}

			#[inline]
			fn has_cursors(&self) -> bool {
				true
			}
		}

		impl From<$ident> for $crate::Cursor {
			fn from(value: $ident) -> Self {
				value.0.into()
			}
		}

		impl From<$ident> for $crate::Token {
			fn from(value: $ident) -> Self {
				value.0.into()
			}
		}

		impl $crate::SemanticEq for $ident {
			fn semantic_eq(&self, s: &Self, tokens: &$crate::Tokens, source_text: &str) -> bool {
				self.0.semantic_eq(&s.0, tokens, source_text)
			}
		}
	};
}

/// Shared body for kinds that store a cursor.
macro_rules! define_kind_common {
	($(#[$meta:meta])* $ident:ident $(| $also:ident)*) => {
		$(#[$meta])*
		#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
		#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
		pub struct $ident($crate::Cursor);

		impl $ident {
			/// Records that this token is missing and returns a zero-length stand-in at the next token's offset.
			pub fn missing<'a>(p: &mut $crate::Parser<'a>) -> Self {
				Self(p.missing($crate::Kind::$ident))
			}

			pub fn associated_whitespace(&self) -> $crate::AssociatedWhitespaceRules {
				self.0.token().associated_whitespace()
			}

			pub fn with_associated_whitespace(&self, rules: $crate::AssociatedWhitespaceRules) -> Self {
				Self(self.0.map_token(|t| t.with_associated_whitespace(rules)))
			}
		}

		impl $crate::ToCursors for $ident {
			fn to_cursors(&self, s: &mut (impl $crate::CursorSink + ?Sized)) {
				s.append((*self).into());
			}

			#[inline]
			fn has_cursors(&self) -> bool {
				true
			}
		}

		impl<'a> $crate::Peek<'a> for $ident {
			const PEEK_KINDSET: $crate::KindSet =
				$crate::KindSet::new(&[$crate::Kind::$ident $(, $crate::Kind::$also)*]);
		}

		impl<'a> $crate::Parse<'a> for $ident {
			fn parse(p: &mut $crate::Parser<'a>) -> $crate::Result<Self> {
				let c = p.next();
				if Self::peek(p, c) { Ok(Self(c)) } else { Err($crate::Diagnostic::new(c, $crate::Diagnostic::unexpected))? }
			}
		}


		impl From<$ident> for $crate::Cursor {
			fn from(value: $ident) -> Self {
				value.0.into()
			}
		}

		impl From<$ident> for $crate::Token {
			fn from(value: $ident) -> Self {
				value.0.into()
			}
		}

	};
}

macro_rules! define_kinds {
	($($(#[$meta:meta])* $ident:ident $(| $also:ident)*,)*) => {
		$(
		define_kind_common!($(#[$meta])* $ident $(| $also)*);

		impl $crate::SemanticEq for $ident {
			fn semantic_eq(&self, s: &Self, tokens: &$crate::Tokens, source_text: &str) -> bool {
				self.0.semantic_eq(&s.0, tokens, source_text)
			}
		}
		)*
	};
}

/// Like [define_kinds!], but for kinds whose content is entirely fixed by the Rust type - once
/// parsing succeeds there is no varying data left to compare (e.g. a [Comma] is always just a
/// `,`; the only bits that could otherwise differ are non-semantic associated-whitespace
/// formatting hints). `semantic_eq` for these kinds is therefore always `true`, skipping the
/// token comparison outright.
macro_rules! define_fixed_kinds {
	($($(#[$meta:meta])* $ident:ident,)*) => {
		$(
		$(#[$meta])*
		#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
		#[cfg_attr(feature = "serde", derive(serde::Serialize))]
		pub struct $ident($crate::TokenId);

		impl $ident {
			/// Records a missing token at the next token's offset.
			pub fn missing(p: &mut $crate::Parser<'_>) -> Self {
				Self(p.missing_id($crate::Kind::$ident))
			}

			pub fn associated_whitespace(&self) -> $crate::AssociatedWhitespaceRules {
				self.0.associated_whitespace()
			}

			pub fn with_associated_whitespace(&self, rules: $crate::AssociatedWhitespaceRules) -> Self {
				Self(self.0.with_associated_whitespace(rules))
			}
		}

		impl From<$ident> for $crate::TokenId {
			#[inline]
			fn from(value: $ident) -> Self {
				value.0
			}
		}

		impl<'a> $crate::Peek<'a> for $ident {
			const PEEK_KINDSET: $crate::KindSet = $crate::KindSet::new(&[$crate::Kind::$ident]);
		}

		impl<'a> $crate::Parse<'a> for $ident {
			fn parse(p: &mut $crate::Parser<'a>) -> $crate::Result<Self> {
				let (id, cursor) = p.advance();
				if Self::peek(p, cursor) {
					let rules = cursor.token().associated_whitespace();
					Ok(Self(if rules.is_none() { id } else { id.with_associated_whitespace(rules) }))
				} else {
					Err($crate::Diagnostic::new(cursor, $crate::Diagnostic::unexpected))?
				}
			}
		}

		impl $crate::ToCursors for $ident {
			fn to_cursors(&self, sink: &mut (impl $crate::CursorSink + ?Sized)) {
				sink.append(sink.cursor(self.0));
			}

			#[inline]
			fn has_cursors(&self) -> bool {
				true
			}
		}

		impl $crate::SemanticEq for $ident {
			#[inline]
			fn semantic_eq(&self, _: &Self, _tokens: &$crate::Tokens, _source_text: &str) -> bool {
				true
			}
		}
		)*
	};
}

macro_rules! define_kind_idents {
	($($(#[$meta:meta])* $ident:ident,)*) => {
		$(
		$(#[$meta])*
		#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
		#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
		pub struct $ident($crate::Cursor);

		impl $crate::ToCursors for $ident {
			fn to_cursors(&self, s: &mut (impl $crate::CursorSink + ?Sized)) {
				s.append((*self).into());
			}

			#[inline]
			fn has_cursors(&self) -> bool {
				true
			}
		}

		impl<'a> $crate::Peek<'a> for $ident {
			const PEEK_KINDSET: $crate::KindSet = $crate::KindSet::new(&[$crate::Kind::$ident]);
		}

		impl<'a> $crate::Parse<'a> for $ident {
			fn parse(p: &mut $crate::Parser<'a>) -> $crate::Result<Self> {
				let c = p.next();
				if Self::peek(p, c) { Ok(Self(c)) } else { Err($crate::Diagnostic::new(c, $crate::Diagnostic::unexpected))? }
			}
		}


		impl From<$ident> for $crate::Kind {
			fn from(value: $ident) -> Self {
				value.0.into()
			}
		}

		impl From<$ident> for $crate::Cursor {
			fn from(value: $ident) -> Self {
				value.0
			}
		}

		impl From<$ident> for $crate::Token {
			fn from(value: $ident) -> Self {
				value.0.into()
			}
		}

		impl $crate::SemanticEq for $ident {
			fn semantic_eq(&self, s: &Self, tokens: &$crate::Tokens, source_text: &str) -> bool {
				self.0.semantic_eq(&s.0, tokens, source_text)
			}
		}

		impl $ident {
			/// Checks if the ident begins with two HYPHEN MINUS (`--`) characters.
			pub fn is_dashed_ident(&self) -> bool {
				self.0.token().is_dashed_ident()
			}
		}
		)*
	};
}

macro_rules! define_name_tokens {
	($(#[$meta:meta])* $name:ident, $kind:ident, $peek:expr) => {
		$(#[$meta])*
		#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
		#[cfg_attr(feature = "serde", derive(serde::Serialize))]
		pub struct $name(crate::TokenId);

		impl $name {
			/// Checks whether the name begins with two hyphens.
			#[inline]
			pub fn is_dashed_ident(self) -> bool {
				self.0.is_dashed_name()
			}

			/// The vendor code from bits 20 through 22 of the static atom, or zero for dynamic atoms.
			#[inline]
			pub fn vendor_code(self) -> u8 {
				self.0.vendor_code()
			}
		}

		impl From<$name> for crate::TokenId {
			#[inline]
			fn from(value: $name) -> Self {
				value.0
			}
		}

		impl From<$name> for Kind {
			fn from(_: $name) -> Self {
				Kind::$kind
			}
		}

		impl<'a> Peek<'a> for $name {
			const PEEK_KINDSET: KindSet = KindSet::new(&[Kind::$kind]);

			#[inline]
			fn peek(_: &Parser<'a>, cursor: Cursor) -> bool {
				cursor == Kind::$kind && ($peek)(cursor)
			}
		}

		impl<'a> Parse<'a> for $name {
			fn parse(p: &mut Parser<'a>) -> Result<Self> {
				let (id, cursor) = p.advance();
				if Self::peek(p, cursor) {
					Ok(Self(id.with_name_flags(cursor.token())))
				} else {
					Err(crate::Diagnostic::new(cursor, crate::Diagnostic::unexpected))?
				}
			}
		}

		impl crate::ToCursors for $name {
			fn to_cursors(&self, sink: &mut (impl CursorSink + ?Sized)) {
				sink.append(sink.cursor(self.0));
			}

			#[inline]
			fn has_cursors(&self) -> bool {
				true
			}
		}

		impl crate::SemanticEq for $name {
			fn semantic_eq(&self, other: &Self, tokens: &crate::Tokens, source_text: &str) -> bool {
				tokens.cursor(self.0).semantic_eq(&tokens.cursor(other.0), tokens, source_text)
			}
		}
	};
}

/// A macro for defining a struct which captures a [T![Delim]][crate::T] with a specific character.
///
/// # Example
///
/// ```
/// use css_parse::*;
/// custom_delim!{
///   /// A £ character.
///   PoundSterling, '£'
/// }
///
/// assert_parse!(EmptyAtomSet::ATOMS, PoundSterling, "£");
/// ```
#[macro_export]
macro_rules! custom_delim {
	($(#[$meta:meta])* $ident:ident, $ch:literal) => {
		$(#[$meta])*
		#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
		#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
		pub struct $ident($crate::T![Delim]);

		impl $ident {
			pub fn associated_whitespace(&self) -> $crate::AssociatedWhitespaceRules {
				self.0.associated_whitespace()
			}

			pub fn with_associated_whitespace(&self, rules: $crate::AssociatedWhitespaceRules) -> Self {
				Self(self.0.with_associated_whitespace(rules))
			}
		}

		impl $crate::ToCursors for $ident {
			fn to_cursors(&self, s: &mut (impl $crate::CursorSink + ?Sized)) {
				s.append((*self).into());
			}

			#[inline]
			fn has_cursors(&self) -> bool {
				true
			}
		}

		impl<'a> $crate::Peek<'a> for $ident {
			fn peek(p: &$crate::Parser<'a>, c: $crate::Cursor) -> bool {
				<$crate::T![Delim] as $crate::Peek>::peek(p, c) && c == $ch
			}
		}

		impl<'a> $crate::Parse<'a> for $ident {
			fn parse(p: &mut $crate::Parser<'a>) -> $crate::Result<Self> {
				use $crate::Peek;
				let delim = p.parse::<$crate::T![Delim]>()?;
				if Self::peek(p, delim.into()) {
					Ok(Self(delim))
				} else {
					Err($crate::Diagnostic::new(delim.into(), $crate::Diagnostic::unexpected))?
				}
			}
		}



		impl From<$ident> for $crate::Cursor {
			fn from(value: $ident) -> Self {
				value.0.into()
			}
		}

		impl PartialEq<char> for $ident {
			fn eq(&self, other: &char) -> bool {
				self.0 == *other
			}
		}

		impl $crate::SemanticEq for $ident {
			#[inline]
			fn semantic_eq(&self, _: &Self, _tokens: &$crate::Tokens, _source_text: &str) -> bool {
				// The character is fixed by the type itself (parsing only succeeds for
				// `$ch`), so there is nothing left to compare.
				true
			}
		}
	};
}

/// A macro for defining a struct which captures two adjacent [T![Delim]][crate::T] tokens, each with a
/// specific character.
///
/// # Example
///
/// ```
/// use css_parse::*;
/// custom_double_delim!{
///   /// Two % adjacent symbols
///   DoublePercent, '%', '%'
/// }
///
/// assert_parse!(EmptyAtomSet::ATOMS, DoublePercent, "%%");
/// ```
#[macro_export]
macro_rules! custom_double_delim {
	($(#[$meta:meta])*$ident: ident, $first: literal, $second: literal) => {
		$(#[$meta])*
		#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
		#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
		pub struct $ident(pub $crate::T![Delim], pub $crate::T![Delim]);

		impl<'a> $crate::Peek<'a> for $ident {
			fn peek(p: &$crate::Parser<'a>, c: $crate::Cursor) -> bool {
				c == $first && p.peek_n(2) == $second
			}
		}

		impl<'a> $crate::Parse<'a> for $ident {
			fn parse(p: &mut $crate::Parser<'a>) -> $crate::Result<Self> {
				let first = p.parse::<$crate::T![Delim]>()?;
				if first != $first {
					let c: Cursor = first.into();
					Err($crate::Diagnostic::new(c, $crate::Diagnostic::expected_delim))?;
				}
				let skip = p.set_skip($crate::KindSet::NONE);
				let second = p.parse::<$crate::T![Delim]>();
				p.set_skip(skip);
				let second = second?;
				if second != $second {
					let c:Cursor = second.into();
					Err($crate::Diagnostic::new(c, $crate::Diagnostic::expected_delim))?;
				}
				Ok(Self(first, second))
			}
		}

		impl<'a> $crate::ToCursors for $ident {
			fn to_cursors(&self, s: &mut (impl $crate::CursorSink + ?Sized)) {
				s.append(self.0.into());
				s.append(self.1.into());
			}

			#[inline]
			fn has_cursors(&self) -> bool {
				true
			}
		}

		impl $crate::SemanticEq for $ident {
			#[inline]
			fn semantic_eq(&self, _: &Self, _tokens: &$crate::Tokens, _source_text: &str) -> bool {
				// Both characters are fixed by the type itself (`$first` then `$second`), so
				// there is nothing left to compare.
				true
			}
		}
	};
}

define_kinds! {
	/// Represents a token with [Kind::Eof]. Use [T![Eof]][crate::T] to refer to this.
	Eof,

	/// Represents a token with [Kind::Comment]. Use [T![Comment]][crate::T] to refer to this.
	Comment,

	/// Represents a token with [Kind::CdcOrCdo]. Use [T![CdcOrCdo]][crate::T] to refer to this.
	CdcOrCdo,

	/// Represents a token with [Kind::BadString]. Use [T![BadString]][crate::T] to refer to this.
	BadString,

	/// Represents a token with [Kind::BadUrl]. Use [T![BadUrl]][crate::T] to refer to this.[
	BadUrl,

	/// Represents a token with [Kind::Delim] or [Kind::Bang], can be any single character. Use [T![Delim]][crate::T] to
	/// refer to this.
	Delim | Bang,
}

define_fixed_kinds! {
	/// Represents a token with [Kind::Colon] - a `:` character. Use [T![:]][crate::T] to refer to this.
	Colon,

	/// Represents a token with [Kind::Semicolon] - a `;` character. Use [T![;]][crate::T] to refer to this.
	Semicolon,

	/// Represents a token with [Kind::Comma] - a `,` character. Use [T![,]][crate::T] to refer to this.
	Comma,

	/// Represents a token with [Kind::LeftCurly] - a `{` character. Use [T!['{']][crate::T] to refer to this.
	LeftCurly,

	/// Represents a token with [Kind::RightCurly] - a `}` character. Use [T!['}']][crate::T] to refer to this.
	RightCurly,

	/// Represents a token with [Kind::LeftSquare] - a `[` character. Use [T!['[']][crate::T] to refer to this.
	LeftSquare,

	/// Represents a token with [Kind::RightSquare] - a `]` character. Use [T![']']][crate::T] to refer to this.
	RightSquare,

	/// Represents a token with [Kind::LeftParen] - a `(` character. Use [T!['(']][crate::T] to refer to this.
	LeftParen,

	/// Represents a token with [Kind::RightParen] - a `(` character. Use [T![')']][crate::T] to refer to this.
	RightParen,
}

impl PartialEq<char> for Delim {
	fn eq(&self, other: &char) -> bool {
		self.0 == *other
	}
}

define_name_tokens! {
	/// Represents a token with [Kind::Ident]. Use [T![Ident]][crate::T] to refer to this.
	Ident, Ident, |_: Cursor| true
}

define_name_tokens! {
	/// Represents a token with [Kind::Function]. Use [T![Function]][crate::T] to refer to this.
	Function, Function, |_: Cursor| true
}

define_kind_idents! {
	/// Represents a token with [Kind::String]. Use [T![String]][crate::T] to refer to this.
	String,

	/// Represents a token with [Kind::Url]. Use [T![Url]][crate::T] to refer to this.
	Url,

	/// Represents a token with [Kind::AtKeyword]. Use [T![AtKeyword]][crate::T] to refer to this.
	AtKeyword,

	/// Represents a token with [Kind::Hash]. Use [T![Hash]][crate::T] to refer to this.
	Hash,
}

/// Represents a token with [Kind::Whitespace]. Use [T![Whitespace]][crate::T] to refer to
/// this.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
pub struct Whitespace(Cursor);
cursor_wrapped!(Whitespace);

impl Whitespace {
	/// Returns a new [Whitespace] with the significance flag set to `significant`.
	///
	/// Whitespace parsed with [Parse] is significant by default: a [Whitespace] in an AST node carries meaning
	/// (a descendant combinator, or the space in `@charset "utf-8";`) and minifiers must keep it. Set this to
	/// `false` for whitespace kept only as trivia, which a minifier is free to remove.
	pub fn with_significant_whitespace(&self, significant: bool) -> Self {
		Self(self.0.map_token(|t| t.with_significant_whitespace(significant)))
	}
}

impl<'a> Peek<'a> for Whitespace {
	const PEEK_KINDSET: KindSet = KindSet::new(&[Kind::Whitespace]);

	fn peek(p: &Parser<'a>, _: Cursor) -> bool {
		// Whitespace needs to peek its own cursor because it was likely given one that skipped Whitespace.
		let c = p.peek_n_with_skip(1, KindSet::COMMENTS);
		c == Kind::Whitespace
	}
}

impl<'a> Parse<'a> for Whitespace {
	fn parse(p: &mut Parser<'a>) -> Result<Self> {
		// Whitespace needs to implement parse so that it can change the skip-state to only ensuring Whitespace
		// is not ignored.
		let skip = p.set_skip(KindSet::COMMENTS);
		let c = p.next();
		p.set_skip(skip);
		if c != Kind::Whitespace {
			Err(crate::Diagnostic::new(c, crate::Diagnostic::unexpected))?
		}
		Ok(Self(c.map_token(|t| t.with_significant_whitespace(true))))
	}
}

define_name_tokens! {
	/// Represents an ident beginning with two hyphens. Use [T![DashedIdent]][crate::T] to refer to this.
	DashedIdent, Ident, |cursor: Cursor| cursor.token().is_dashed_ident()
}

/// Represents a token with [Kind::Dimension]. Use [T![Dimension]][crate::T] to refer to this.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
pub struct Dimension(Cursor);
cursor_wrapped!(Dimension);

impl PartialEq<f32> for Dimension {
	fn eq(&self, other: &f32) -> bool {
		self.0.token().value() == *other
	}
}

impl<'a> Peek<'a> for Dimension {
	const PEEK_KINDSET: KindSet = KindSet::new(&[Kind::Dimension]);
}

impl<'a> Parse<'a> for Dimension {
	fn parse(p: &mut Parser<'a>) -> Result<Self> {
		let c = p.next();
		if Self::peek(p, c) { Ok(Self(c)) } else { Err(crate::Diagnostic::new(c, crate::Diagnostic::unexpected))? }
	}
}

impl From<Dimension> for f32 {
	fn from(val: Dimension) -> Self {
		val.0.token().value()
	}
}

impl ToNumberValue for Dimension {
	fn to_number_value(&self) -> Option<f32> {
		Some(self.0.token().value())
	}
}

impl Dimension {
	/// Returns the [f32] representation of the dimension's value.
	pub fn value(&self) -> f32 {
		self.0.token().value()
	}

	/// Marks the dimension's type (integer or number) as required, so minification preserves it.
	pub fn preserve_type(self) -> Self {
		Self(self.0.map_token(|t| t.with_numeric_type_required()))
	}
}

/// Represents a token with [Kind::Number]. Use [T![Number]][crate::T] to refer to this.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
pub struct Number(Cursor);
cursor_wrapped!(Number);

impl Number {
	/// Returns the [f32] representation of the number's value.
	pub fn value(&self) -> f32 {
		self.0.token().value()
	}

	pub fn is_int(&self) -> bool {
		self.0.token().is_int()
	}

	pub fn is_float(&self) -> bool {
		self.0.token().is_float()
	}

	pub fn has_sign(&self) -> bool {
		self.0.token().has_sign()
	}

	pub fn preserve_sign(self) -> Self {
		if self.has_sign() { Self(self.0.map_token(|t| t.with_sign_required())) } else { self }
	}

	/// Marks the number's type (integer or number) as required, so minification preserves it.
	pub fn preserve_type(self) -> Self {
		Self(self.0.map_token(|t| t.with_numeric_type_required()))
	}
}

impl<'a> Peek<'a> for Number {
	const PEEK_KINDSET: KindSet = KindSet::new(&[Kind::Number]);
}

impl<'a> Parse<'a> for Number {
	fn parse(p: &mut Parser<'a>) -> Result<Self> {
		let c = p.next();
		if Self::peek(p, c) { Ok(Self(c)) } else { Err(crate::Diagnostic::new(c, crate::Diagnostic::unexpected))? }
	}
}

impl From<Number> for f32 {
	fn from(value: Number) -> Self {
		value.value()
	}
}

impl From<Number> for i32 {
	fn from(value: Number) -> Self {
		value.value() as i32
	}
}

impl PartialEq<f32> for Number {
	fn eq(&self, other: &f32) -> bool {
		self.value() == *other
	}
}

impl ToNumberValue for Number {
	fn to_number_value(&self) -> Option<f32> {
		Some(self.value())
	}
}

impl ToNormalisedValue for Number {
	fn to_normalised_value(&self) -> Option<f32> {
		self.to_number_value()
	}
}

/// Various [T!s][crate::T] representing a [T![Delim]][crate::T], but each represents a discrete character.
pub mod delim {
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `&`. Use [T![&]][crate::T] to
		/// refer to this.
		And, '&'
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `@`. Use [T![@]][crate::T] to
		/// refer to this. Not to be conused with [T![AtKeyword]][crate::T] which represents a token with
		/// [Kind::AtKeyword][crate::Kind::AtKeyword].
		At, '@'
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `^`. Use [T![^]][crate::T] to
		/// refer to this.
		Caret, '^'
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `-`. Use [T![-]][crate::T] to
		/// refer to this.
		Dash, '-'
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `$`. Use [T![$]][crate::T] to
		/// refer to this.
		Dollar, '$'
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `.`. Use [T![.]][crate::T] to
		/// refer to this.
		Dot, '.'
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `=`. Use [T![=]][crate::T] to
		/// refer to this.
		Eq, '='
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `>`. Use [T![>]][crate::T] to
		/// refer to this.
		Gt, '>'
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `#`. Use [T![#]][crate::T] to
		/// refer to this. Not to be conused with [T![Hash]][crate::T] which represents a token with
		/// [Kind::Hash][crate::Kind::Hash].
		Hash, '#'
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `<`. Use [T![<]][crate::T] to
		/// refer to this.
		Lt, '<'
	}
	custom_delim! {
		/// Represents a token with [Kind::Bang][crate::Kind::Bang] - a `!` character. Use [T![!]][crate::T] to refer to
		/// this.
		Bang, '!'
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `|`. Use [T![|]][crate::T] to
		/// refer to this.
		Or, '|'
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `%`. Use [T![%]][crate::T] to
		/// refer to this.
		Percent, '%'
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `+`. Use [T![+]][crate::T] to
		/// refer to this.
		Plus, '+'
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `?`. Use [T![?]][crate::T] to
		/// refer to this.
		Question, '?'
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `/`. Use [T![/]][crate::T] to
		/// refer to this.
		Slash, '/'
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `*`. Use [T![*]][crate::T] to
		/// refer to this.
		Star, '*'
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `~`. Use [T![~]][crate::T] to
		/// refer to this.
		Tilde, '~'
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char `_`. Use [T![_]][crate::T] to
		/// refer to this.
		Underscore, '_'
	}
	custom_delim! {
		/// Represents a token with [Kind::Delim][crate::Kind::Delim] that has the char ```. Use [T!['`']][crate::T] to
		/// refer to this.
		Backtick, '`'
	}
}

/// Various [T!s][crate::T] representing two consecutive tokens that cannot be separated by any other tokens. These are
/// convenient as it can be tricky to parse two consecutive tokens given the default behaviour of the parser is to skip
/// whitespace and comments.
pub mod double {
	use crate::{Cursor, CursorSink, Kind, KindSet, Parse, Parser, Peek, Result, SemanticEq, T, ToCursors, Tokens};

	custom_double_delim! {
		/// Represents a two consecutive tokens with [Kind::Delim] that cannot be separated by any
		/// other token. The first token has the char `>` while the second has the char `=`, representing `>=`. Use
		/// [T![>=]][crate::T] to refer to this.
		GreaterThanEqual, '>', '='
	}
	custom_double_delim! {
		/// Represents a two consecutive tokens with [Kind::Delim] that cannot be separated by any
		/// other token. The first token has the char `<` while the second has the char `=`, representing `<=`. Use
		/// [T![<=]][crate::T] to refer to this.
		LessThanEqual, '<', '='
	}
	custom_double_delim! {
		/// Represents a two consecutive tokens with [Kind::Delim] that cannot be separated by any
		/// other token. The first token has the char `*` while the second has the char `|`, representing `*|`. Use
		/// [T![*|]][crate::T] to refer to this.
		StarPipe, '*', '|'
	}
	custom_double_delim! {
		/// Represents a two consecutive tokens with [Kind::Delim] that cannot be separated by any
		/// other token. The first token has the char `|` while the second has the char `|`, representing `||`. Use
		/// [T![||]][crate::T] to refer to this.
		PipePipe, '|', '|'
	}
	custom_double_delim! {
		/// Represents a two consecutive tokens with [Kind::Delim] that cannot be separated by any
		/// other token. The first token has the char `=` while the second has the char `=`, representing `==`. Use
		/// [T![==]][crate::T] to refer to this.
		EqualEqual, '=', '='
	}
	custom_double_delim! {
		/// Represents a two consecutive tokens with [Kind::Delim] that cannot be separated by any
		/// other token. The first token has the char `~` while the second has the char `=`, representing `~=`. Use
		/// [T![~=]][crate::T] to refer to this.
		TildeEqual, '~', '='
	}
	custom_double_delim! {
		/// Represents a two consecutive tokens with [Kind::Delim] that cannot be separated by any
		/// other token. The first token has the char `|` while the second has the char `=`, representing `|=`. Use
		/// [T![|=]][crate::T] to refer to this.
		PipeEqual, '|', '='
	}
	custom_double_delim! {
		/// Represents a two consecutive tokens with [Kind::Delim] that cannot be separated by any
		/// other token. The first token has the char `^` while the second has the char `=`, representing `^=`. Use
		/// [T![\^=]][crate::T] to refer to this.
		CaretEqual, '^', '='
	}
	custom_double_delim! {
		/// Represents a two consecutive tokens with [Kind::Delim] that cannot be separated by any
		/// other token. The first token has the char `$` while the second has the char `=`, representing `$=`. Use
		/// [T![$=]][crate::T] to refer to this.
		DollarEqual, '$', '='
	}
	custom_double_delim! {
		/// Represents a two consecutive tokens with [Kind::Delim] that cannot be separated by any
		/// other token. The first token has the char `*` while the second has the char `=`, representing `*=`. Use
		/// [T![*=]][crate::T] to refer to this.
		StarEqual, '*', '='
	}
	custom_double_delim! {
		/// Represents a [Kind::Bang] token followed by a [Kind::Delim] token, that cannot be separated by any
		/// other token. The first token has the char `!` while the second has the char `=`, representing `!=`. Use
		/// [T![!=]][crate::T] to refer to this.
		BangEqual, '!', '='
	}

	/// Represents a two consecutive tokens with [Kind::Colon] that cannot be separated by any other token, representing
	/// `::`. Use [T![::]][crate::T] to refer to this.
	#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
	#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
	pub struct ColonColon(T![:], T![:]);

	impl<'a> Peek<'a> for ColonColon {
		fn peek(p: &Parser<'a>, c: Cursor) -> bool {
			c == Kind::Colon && p.peek_n(2) == Kind::Colon
		}
	}

	impl<'a> Parse<'a> for ColonColon {
		fn parse(p: &mut Parser<'a>) -> Result<Self> {
			let first = p.parse::<T![:]>()?;
			let skip = p.set_skip(KindSet::new(&[Kind::Comment]));
			let second = p.parse::<T![:]>();
			p.set_skip(skip);
			Ok(Self(first, second?))
		}
	}

	impl ToCursors for ColonColon {
		fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
			self.0.to_cursors(s);
			self.1.to_cursors(s);
		}

		#[inline]
		fn has_cursors(&self) -> bool {
			true
		}
	}

	impl SemanticEq for ColonColon {
		#[inline]
		fn semantic_eq(&self, _: &Self, _tokens: &Tokens, _source_text: &str) -> bool {
			// Both `:` characters are fixed by the type itself, so there is nothing left to
			// compare.
			true
		}
	}
}

/// Represents any possible single token. Use [T![Any]][crate::T] to refer to this.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
pub struct Any(Cursor);
cursor_wrapped!(Any);

impl<'a> Peek<'a> for Any {
	fn peek(_: &Parser<'a>, _: Cursor) -> bool {
		true
	}
}

impl<'a> Parse<'a> for Any {
	fn parse(p: &mut Parser<'a>) -> Result<Self> {
		let c = p.next();
		Ok(Self(c))
	}
}

/// Represents a token with either [Kind::LeftCurly], [Kind::LeftParen] or [Kind::LeftSquare]. Use
/// [T![PairWiseStart]][crate::T] to refer to this.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
pub struct PairWiseStart(Cursor);
cursor_wrapped!(PairWiseStart);

impl PairWiseStart {
	pub fn kind(&self) -> Kind {
		self.0.token().kind()
	}

	pub fn end(&self) -> Kind {
		match self.kind() {
			Kind::LeftCurly => Kind::RightCurly,
			Kind::LeftParen => Kind::RightParen,
			Kind::LeftSquare => Kind::RightSquare,
			k => k,
		}
	}
}

impl<'a> Peek<'a> for PairWiseStart {
	const PEEK_KINDSET: KindSet = KindSet::new(&[Kind::LeftCurly, Kind::LeftSquare, Kind::LeftParen]);
}

impl<'a> Parse<'a> for PairWiseStart {
	fn parse(p: &mut Parser<'a>) -> Result<Self> {
		let c = p.next();
		if Self::peek(p, c) { Ok(Self(c)) } else { Err(crate::Diagnostic::new(c, crate::Diagnostic::unexpected))? }
	}
}

/// Represents a token with either [Kind::RightCurly], [Kind::RightParen] or [Kind::RightSquare]. Use
/// [T![PairWiseEnd]][crate::T] to refer to this.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
pub struct PairWiseEnd(Cursor);
cursor_wrapped!(PairWiseEnd);

impl PairWiseEnd {
	pub fn kind(&self) -> Kind {
		self.0.token().kind()
	}

	pub fn start(&self) -> Kind {
		match self.kind() {
			Kind::RightCurly | Kind::BadRightCurly => Kind::LeftCurly,
			Kind::RightParen | Kind::BadRightParen => Kind::LeftParen,
			Kind::RightSquare | Kind::BadRightSquare => Kind::LeftSquare,
			k => k,
		}
	}

	/// Records that the closing token of `kind` is missing and returns a zero-length stand-in at the next token's
	/// offset.
	pub fn missing<'a>(p: &mut Parser<'a>, kind: Kind) -> Self {
		Self(p.missing(kind))
	}
}

impl<'a> Peek<'a> for PairWiseEnd {
	const PEEK_KINDSET: KindSet = KindSet::new(&[Kind::RightCurly, Kind::RightSquare, Kind::RightParen]);
}

impl<'a> Parse<'a> for PairWiseEnd {
	fn parse(p: &mut Parser<'a>) -> Result<Self> {
		let c = p.next();
		if Self::peek(p, c) { Ok(Self(c)) } else { Err(crate::Diagnostic::new(c, crate::Diagnostic::unexpected))? }
	}
}

/// The [T!][crate::T] macro expands to the name of a type representing the Token of the same name. These can be used in struct
/// fields to type child nodes.
#[macro_export]
macro_rules! T {
	[:] => { $crate::token_macros::Colon };
	[;] => { $crate::token_macros::Semicolon };
	[,] => { $crate::token_macros::Comma };
	['{'] => { $crate::token_macros::LeftCurly };
	['}'] => { $crate::token_macros::RightCurly };
	['['] => { $crate::token_macros::LeftSquare };
	[']'] => { $crate::token_macros::RightSquare };
	['('] => { $crate::token_macros::LeftParen };
	[')'] => { $crate::token_macros::RightParen };
	[' '] => { $crate::token_macros::Whitespace };

	[&] => { $crate::token_macros::delim::And };
	[@] => { $crate::token_macros::delim::At };
	[^] => { $crate::token_macros::delim::Caret };
	[-] => { $crate::token_macros::delim::Dash };
	[$] => { $crate::token_macros::delim::Dollar };
	[.] => { $crate::token_macros::delim::Dot };
	[=] => { $crate::token_macros::delim::Eq };
	[>] => { $crate::token_macros::delim::Gt };
	[#] => { $crate::token_macros::delim::Hash };
	[<] => { $crate::token_macros::delim::Lt };
	[!] => { $crate::token_macros::delim::Bang };
	[|] => { $crate::token_macros::delim::Or };
	[%] => { $crate::token_macros::delim::Percent };
	[+] => { $crate::token_macros::delim::Plus };
	[?] => { $crate::token_macros::delim::Question };
	[/] => { $crate::token_macros::delim::Slash };
	[*] => { $crate::token_macros::delim::Star };
	[~] => { $crate::token_macros::delim::Tilde };
	[_] => { $crate::token_macros::delim::Underscore };
	['`'] => { $crate::token_macros::delim::Backtick };

	[>=] => { $crate::token_macros::double::GreaterThanEqual };
	[<=] => { $crate::token_macros::double::LessThanEqual };
	[*|] => { $crate::token_macros::double::StarPipe };
	[::] => { $crate::token_macros::double::ColonColon };
	[||] => { $crate::token_macros::double::PipePipe };
	[==] => { $crate::token_macros::double::EqualEqual };
	[~=] => { $crate::token_macros::double::TildeEqual };
	[|=] => { $crate::token_macros::double::PipeEqual };
	[^=] => { $crate::token_macros::double::CaretEqual };
	["$="] => { $crate::token_macros::double::DollarEqual };
	[*=] => { $crate::token_macros::double::StarEqual };
	[!=] => { $crate::token_macros::double::BangEqual };

	[Dimension::$ident: ident] => { $crate::token_macros::dimension::$ident };

	[!important] => { $crate::token_macros::double::BangImportant };

	[$ident:ident] => { $crate::token_macros::$ident }
}

#[cfg(test)]
mod fixed_kind_semantic_eq_tests {
	use super::*;
	use crate::{Arena, SemanticEq, TokenId, Tokens};
	use css_lexer::AssociatedWhitespaceRules;

	// Colon, Semicolon, Comma, and the paren/curly/square brackets are "delim-like": they
	// share Delim's bit layout and can carry non-semantic associated-whitespace formatting
	// hints, which makes two otherwise-identical tokens compare unequal via plain `PartialEq`.
	// `semantic_eq` must ignore this entirely for these kinds, since there is no other varying
	// content once the type is known.
	#[test]
	fn fixed_punctuation_kinds_are_always_semantic_eq() {
		let alloc = Arena::new();
		macro_rules! check {
			($ty:ident) => {{
				let plain = $ty(TokenId::from_position(0));
				let with_rule = plain.with_associated_whitespace(AssociatedWhitespaceRules::EnforceBefore);
				assert_ne!(
					plain,
					with_rule,
					"associated whitespace should still affect PartialEq for {}",
					stringify!($ty)
				);
				assert!(
					plain.semantic_eq(&with_rule, &Tokens::empty(&alloc), ""),
					"{} should always be semantic_eq regardless of associated whitespace",
					stringify!($ty)
				);
			}};
		}
		check!(Colon);
		check!(Semicolon);
		check!(Comma);
		check!(LeftCurly);
		check!(RightCurly);
		check!(LeftSquare);
		check!(RightSquare);
		check!(LeftParen);
		check!(RightParen);
	}
}
