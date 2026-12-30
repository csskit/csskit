use crate::Kind;

/// Match a token against one or more [Kinds][Kind].
///
/// Each [Kind] represents the token "type". [KindSet] is a bitmask of all possible [Kinds][Kind]. This is useful for
/// efficiently comparing a token to see if it matches N token [Kinds][Kind].
///
/// # Example
///
/// ```
/// use css_lexer::*;
/// let mut lexer = Lexer::new(&EmptyAtomSet::ATOMS, "width: 1px");
/// // The first token is either an AtKeyword, Ident or Function:
/// assert_eq!(lexer.advance(), KindSet::new(&[Kind::AtKeyword, Kind::Ident, Kind::Function]));
/// ```
#[derive(Default, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KindSet(u64);

impl KindSet {
	/// A [KindSet] that matches no [Kinds][Kind].
	pub const NONE: KindSet = KindSet::new(&[]);

	/// A [KindSet] that matches all trivia; [Kind::Whitespace] and [Kind::Comment].
	pub const TRIVIA: KindSet = KindSet::new(&[Kind::Whitespace, Kind::Comment]);

	/// A [KindSet] that matches just Whitespace. This is the same as [Kind::Whitespace] but can be useful to apply to
	/// functions that expect a [KindSet] rather than [Kind].
	pub const WHITESPACE: KindSet = KindSet::new(&[Kind::Whitespace]);

	/// A [KindSet] that matches just Whitespace. This is the same as [Kind::Comment] but can be useful to apply to
	/// functions that expect a [KindSet] rather than [Kind].
	pub const COMMENTS: KindSet = KindSet::new(&[Kind::Comment]);

	/// A [KindSet] that matches just Whitespace or Semicolons.
	pub const WHITESPACE_OR_SEMICOLON: KindSet = KindSet::new(&[Kind::Whitespace, Kind::Semicolon]);

	/// A [KindSet] that matches either [Kind::RightCurly] or [Kind::Semicolon]. This is useful for matching
	/// stop-tokens, for example checking the end of a declaration.
	pub const RIGHT_CURLY_OR_SEMICOLON: KindSet = KindSet::new(&[Kind::RightCurly, Kind::Semicolon]);

	/// A [KindSet] that matches [Kind::RightCurly], [Kind::Semicolon] or [Kind::Bang]. This is useful for matching
	/// stop-tokens for a declaration's value, which ends before any `!important`.
	pub const RIGHT_CURLY_SEMICOLON_OR_BANG: KindSet = KindSet::new(&[Kind::RightCurly, Kind::Semicolon, Kind::Bang]);

	/// A [KindSet] that matches [Kind::RightCurly], [Kind::Semicolon] or [Kind::RightParen]. This is useful for
	/// matching stop-tokens for a declaration.
	pub const RIGHT_CURLY_SEMICOLON_OR_RIGHT_PAREN: KindSet =
		KindSet::new(&[Kind::RightCurly, Kind::Semicolon, Kind::RightParen]);

	/// A [KindSet] that matches either [Kind::LeftCurly] or [Kind::Semicolon]. This is useful for matching
	/// stop-tokens, for example checking the end of an at-rule prelude.
	pub const LEFT_CURLY_OR_SEMICOLON: KindSet = KindSet::new(&[Kind::LeftCurly, Kind::Semicolon]);

	/// A [KindSet] that matches either [Kind::LeftCurly] or [Kind::RightParen] or [Kind::Semicolon]. This is useful for
	/// matching stop-tokens, for example checking the end of a function.
	pub const LEFT_CURLY_RIGHT_PAREN_OR_SEMICOLON: KindSet =
		KindSet::new(&[Kind::LeftCurly, Kind::RightParen, Kind::Semicolon]);

	/// A [KindSet] that matches either [Kind::LeftCurly] or [Kind::RightParen] or [Kind::Comma] or [Kind::Semicolon].
	/// This is useful for matching stop-tokens, for example checking the end of a function or Selector.
	pub const LEFT_CURLY_RIGHT_PAREN_COMMA_OR_SEMICOLON: KindSet =
		KindSet::new(&[Kind::LeftCurly, Kind::RightParen, Kind::Comma, Kind::Semicolon]);

	/// A [KindSet] that matches either [Kind::Ident], [Kind::AtKeyword], [Kind::Function], [Kind::Hash].
	pub const IDENT_LIKE: KindSet = KindSet::new(&[Kind::Ident, Kind::AtKeyword, Kind::Function, Kind::Hash]);

	/// A [KindSet] that matches token kinds which can carry atom string content: [Kind::Ident], [Kind::Function],
	/// [Kind::AtKeyword], and [Kind::Dimension]. These are the only kinds for which
	/// [Token::atom_bits][crate::Token::atom_bits] may return a non-zero value.
	pub const ATOM_LIKE: KindSet = KindSet::new(&[Kind::Ident, Kind::Function, Kind::AtKeyword, Kind::Dimension]);

	/// A [KindSet] that matches the kinds which name something, such as [Kind::Ident] or
	/// [Kind::String].
	pub const NAMED: KindSet = KindSet::new(&[
		Kind::Ident,
		Kind::Function,
		Kind::AtKeyword,
		Kind::Hash,
		Kind::String,
		Kind::Url,
		Kind::Comment,
		Kind::UnicodeRange,
		Kind::Dimension,
		Kind::BadIdent,
		Kind::BadFunction,
		Kind::BadAtKeyword,
		Kind::BadHash,
		Kind::BadString,
		Kind::BadUrl,
		Kind::BadComment,
		Kind::BadDimension,
	]);

	/// A [KindSet] that matches any single character token, such as [Kind::Delim] or [Kind::Colon] - [Kind::Bang].
	pub const DELIM_LIKE: KindSet = KindSet::new(&[
		Kind::Delim,
		Kind::Colon,
		Kind::Semicolon,
		Kind::Comma,
		Kind::LeftSquare,
		Kind::RightSquare,
		Kind::LeftParen,
		Kind::RightParen,
		Kind::LeftCurly,
		Kind::RightCurly,
		Kind::Bang,
	]);

	/// A [KindSet] that matches either [Kind::LeftCurly], [Kind::LeftParen], [Kind::LeftSquare].
	pub const PAIRWISE_START: KindSet = KindSet::new(&[Kind::LeftCurly, Kind::LeftParen, Kind::LeftSquare]);
	///
	/// A [KindSet] that matches either [Kind::RightCurly], [Kind::RightParen], [Kind::RightSquare].
	pub const PAIRWISE_END: KindSet = KindSet::new(&[Kind::RightCurly, Kind::RightParen, Kind::RightSquare]);

	/// A [KindSet] that matches _any_ token.
	pub const ANY: KindSet = KindSet(u64::MAX);

	/// Creates a new [KindSet] with the combination of all given [Kinds][Kind].
	///
	/// This function is marked `const` to allow creation of const [KindSets][KindSet].
	pub const fn new(kinds: &[Kind]) -> Self {
		let mut u = 0;
		let mut i = 0;
		let len = kinds.len();
		while i < len {
			u |= 1 << (kinds[i] as u8 & 0b111111);
			i += 1;
		}
		Self(u)
	}

	/// Returns a new [KindSet] with the addition of the supplied [Kind].
	///
	/// This function is marked `const` to allow creation of const [KindSets][KindSet].
	pub const fn add(&self, kind: Kind) -> Self {
		Self(self.0 | (1 << (kind as u8 & 0b111111)))
	}

	/// Returns a new [KindSet] combined with the other [KindSet].
	///
	/// This function is marked `const` to allow creation of const [KindSets][KindSet].
	pub const fn combine(&self, ks: KindSet) -> Self {
		Self(self.0 | ks.0)
	}

	/// Returns a new [KindSet] without the supplied [Kind].
	///
	/// This function is marked `const` to allow creation of const [KindSets][KindSet].
	pub const fn remove(&self, kind: Kind) -> Self {
		Self(self.0 ^ (1 << (kind as u8 & 0b111111)))
	}

	/// Check if a [KindSet] contains the subpplied [Kind].
	pub const fn contains(&self, kind: Kind) -> bool {
		self.0 & (1 << (kind as u8 & 0b111111)) != 0
	}

	pub(crate) const fn contains_bits(&self, kind_bits: u8) -> bool {
		self.0 & (1 << (kind_bits & 0b111111)) != 0
	}
}

#[test]
fn test_kindset_contains() {
	let set = KindSet::new(&[Kind::Eof, Kind::Whitespace, Kind::Comment]);
	assert!(set.contains(Kind::Eof));
	assert!(set.contains(Kind::Whitespace));
	assert!(set.contains(Kind::Comment));
	assert!(!set.contains(Kind::String));
	assert!(!set.contains(Kind::Url));

	let set = KindSet::new(&[Kind::LeftCurly, Kind::LeftSquare, Kind::LeftParen]);

	assert!(set.contains(Kind::LeftCurly));
	assert!(!set.contains(Kind::RightCurly));
	assert!(set.contains(Kind::LeftSquare));
	assert!(!set.contains(Kind::RightSquare));
	assert!(set.contains(Kind::LeftParen));
	assert!(!set.contains(Kind::RightParen));
	assert!(!set.contains(Kind::Ident));

	assert!(KindSet::COMMENTS.contains(Kind::Comment));
	assert!(!KindSet::COMMENTS.contains(Kind::Delim));
}

#[test]
fn test_kindset_add_remove() {
	let k_ident = KindSet::new(&[Kind::Ident]);
	let k_ident_eof = k_ident.add(Kind::Eof);
	assert!(k_ident.contains(Kind::Ident));
	assert!(k_ident_eof.contains(Kind::Ident));
	assert!(k_ident_eof.contains(Kind::Eof));
	assert!(!k_ident_eof.remove(Kind::Eof).contains(Kind::Eof));
}
