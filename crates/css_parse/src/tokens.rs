use crate::{Arena, AssociatedWhitespaceRules, Cursor, Kind, Span, Token, Vec};
use std::{fmt, num::NonZeroU32, ops::Index};

/// How many bytes of source text to expect per token when reserving a table. Stylesheets average between three and six,
/// so few tables have to grow.
const SOURCE_BYTES_PER_TOKEN: usize = 3;

/// How many low bits of a [TokenId] hold its adjustment. The bits above them hold the position of its token plus one, so
/// that ids order by position first.
const ADJUSTMENT_BITS: u32 = 4;
const ADJUSTMENT_MASK: u32 = (1 << ADJUSTMENT_BITS) - 1;

/// The adjustment of a delim or other single character token: its [AssociatedWhitespaceRules].
const ASSOCIATED_WHITESPACE_MASK: u32 = 0b111;

/// The adjustment of a whitespace token.
const SIGNIFICANT_WHITESPACE: u32 = 0b1;

/// The adjustments of a number token. A dimension token has only the first.
const NUMERIC_TYPE_REQUIRED: u32 = 0b01;
const SIGN_REQUIRED: u32 = 0b10;

const DASHED_NAME: u32 = 0b1000;
const VENDOR_CODE_MASK: u32 = 0b0111;
const CLEAR_ASSOCIATED_WHITESPACE: u32 = 0b1000;

/// How many tokens a table can hold.
const MAX_TOKENS: usize = (u32::MAX >> ADJUSTMENT_BITS) as usize;

/// Identifies a token in a [Tokens] table. It takes 4 bytes, and so does `Option<TokenId>`.
///
/// An id can also adjust its token, for example to mark whitespace as significant. [Tokens::cursor] applies the
/// adjustment as it reads the token, so the table itself never changes. The setters mirror those of [Token], and only
/// make sense for the kinds of token which the [Token] setter of the same name accepts.
///
/// Ids of one table order by the position of their token in it, whatever their adjustments. Two ids are equal only if
/// their adjustments are too.
/// With `serde`, the encoded integer contains the one-based table position in its high 28 bits.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct TokenId(NonZeroU32);

impl TokenId {
	#[inline]
	pub(crate) const fn from_position(position: usize) -> Self {
		debug_assert!(position < MAX_TOKENS);
		Self(NonZeroU32::MIN.saturating_add(((position as u32 + 1) << ADJUSTMENT_BITS) - 1))
	}

	#[inline]
	const fn position(self) -> usize {
		(self.0.get() >> ADJUSTMENT_BITS) as usize - 1
	}
	#[inline]
	pub(crate) fn with_name_flags(self, token: Token) -> Self {
		let static_vendor = token.atom_bits() >> 20;
		let vendor = if static_vendor <= VENDOR_CODE_MASK { static_vendor } else { 0 };
		Self(self.0 | vendor | if token.is_dashed_ident() { DASHED_NAME } else { 0 })
	}

	#[inline]
	pub(crate) const fn is_dashed_name(self) -> bool {
		self.has_adjustment(DASHED_NAME)
	}

	#[inline]
	pub(crate) const fn vendor_code(self) -> u8 {
		(self.0.get() & VENDOR_CODE_MASK) as u8
	}

	/// Sets the [AssociatedWhitespaceRules] of a delim or other single character token, replacing any this id had before.
	#[inline]
	pub fn with_associated_whitespace(self, rules: AssociatedWhitespaceRules) -> Self {
		let bits = u32::from(rules.bits()) & ASSOCIATED_WHITESPACE_MASK;
		self.replace_adjustment(if bits == 0 { CLEAR_ASSOCIATED_WHITESPACE } else { bits })
	}

	#[inline]
	pub(crate) fn associated_whitespace(self) -> AssociatedWhitespaceRules {
		AssociatedWhitespaceRules::from((self.0.get() & ASSOCIATED_WHITESPACE_MASK) as u8)
	}

	/// Sets whether a whitespace token is significant, replacing what this id had before.
	#[inline]
	pub fn with_significant_whitespace(self, significant: bool) -> Self {
		self.replace_adjustment(if significant { SIGNIFICANT_WHITESPACE } else { 0 })
	}

	/// Marks the sign of a number token as required, keeping any other mark.
	#[inline]
	pub fn with_sign_required(self) -> Self {
		Self(self.0 | SIGN_REQUIRED)
	}

	/// Marks the type (integer or number) of a number or dimension token as required, keeping any other mark.
	#[inline]
	pub fn with_numeric_type_required(self) -> Self {
		Self(self.0 | NUMERIC_TYPE_REQUIRED)
	}

	#[inline]
	fn replace_adjustment(self, adjustment: u32) -> Self {
		Self(Self::from_position(self.position()).0 | adjustment)
	}

	#[inline]
	const fn has_adjustment(self, mask: u32) -> bool {
		self.0.get() & mask != 0
	}

	#[inline]
	fn adjust(self, cursor: Cursor) -> Cursor {
		if self.has_adjustment(ADJUSTMENT_MASK) { cursor.map_token(|token| self.adjust_token(token)) } else { cursor }
	}

	fn adjust_token(self, token: Token) -> Token {
		match token.kind() {
			Kind::Whitespace => token.with_significant_whitespace(self.has_adjustment(SIGNIFICANT_WHITESPACE)),
			Kind::Number | Kind::Dimension => {
				let mut adjusted = token;
				if self.has_adjustment(SIGN_REQUIRED) {
					adjusted = adjusted.with_sign_required();
				}
				if self.has_adjustment(NUMERIC_TYPE_REQUIRED) {
					adjusted = adjusted.with_numeric_type_required();
				}
				adjusted
			}
			Kind::Ident | Kind::Function => token,
			_ => token.with_associated_whitespace(self.associated_whitespace()),
		}
	}
}

impl fmt::Debug for TokenId {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(formatter, "TokenId({}", self.position())?;
		if self.has_adjustment(ADJUSTMENT_MASK) {
			write!(formatter, ", {:#06b}", self.0.get() & ADJUSTMENT_MASK)?;
		}
		formatter.write_str(")")
	}
}

/// A run of tokens which the [Parser][crate::Parser] skipped together, such as the whitespace and comments between two
/// others. It belongs to the token after it, and is never empty.
///
/// Both ends are positions in the [Tokens] table the parser read from.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct TriviaRun {
	/// The position of the first token in the run.
	pub start: u32,
	/// The position just after the last token in the run, which is that of the token the run belongs to. This can be the
	/// [Kind::Eof][crate::Kind::Eof] token.
	pub end: u32,
}

/// The tokens of a source text in source order, plus any tokens added after it.
///
/// This stores a run of [Cursor]s, including whitespace and comments, followed
/// by one [Kind::Eof][crate::Kind::Eof]. Empty source will be just that cursor.
#[derive(Debug)]
pub struct Tokens<'a> {
	source: Vec<'a, Cursor>,
	added: Vec<'a, Cursor>,
}

impl<'a> Tokens<'a> {
	/// Collects `cursors`, which come from the text that `span` covers.
	///
	/// Panics if there are more than a [TokenId] can tell apart, which is about 268 million.
	pub fn new(alloc: &'a Arena, span: Span, cursors: impl Iterator<Item = Cursor>) -> Self {
		let mut source = Vec::with_capacity_in(span.len() as usize / SOURCE_BYTES_PER_TOKEN + 1, alloc);
		source.extend(cursors);
		source.push(Cursor::new(span.end(), Token::EOF));
		source.shrink_to_fit();
		let tokens = Self { source, added: Vec::new_in(alloc) };
		tokens.assert_ids_fit();
		tokens
	}

	/// A table which holds no tokens, not even an EOF, and allocates nothing.
	pub fn empty(alloc: &'a Arena) -> Self {
		Self { source: Vec::new_in(alloc), added: Vec::new_in(alloc) }
	}

	/// Adds `cursors`, which come from the text that `span` covers, and an EOF. Returns the position of the first.
	pub(crate) fn add_fragment(&mut self, span: Span, cursors: impl Iterator<Item = Cursor>) -> usize {
		let start = self.source.len() + self.added.len();
		self.added.reserve(span.len() as usize / SOURCE_BYTES_PER_TOKEN + 1);
		self.added.extend(cursors);
		self.added.push(Cursor::new(span.end(), Token::EOF));
		self.assert_ids_fit();
		start
	}

	pub(crate) fn add_synthetic(&mut self, cursor: Cursor) -> TokenId {
		let position = self.source.len() + self.added.len();
		self.added.push(cursor);
		self.assert_ids_fit();
		TokenId::from_position(position)
	}

	#[inline]
	fn assert_ids_fit(&self) {
		let len = self.source.len() + self.added.len();
		assert!(len <= MAX_TOKENS, "{len} tokens is more than the {MAX_TOKENS} which a TokenId can tell apart");
	}

	/// The cursor of the token which `id` stands for, with the adjustments of `id` applied.
	#[inline]
	pub fn cursor(&self, id: TokenId) -> Cursor {
		id.adjust(self[id.position()])
	}

	/// Iterates over all cursors in table position order, including fragment tokens.
	pub fn iter(&self) -> impl ExactSizeIterator<Item = &Cursor> {
		(0..self.source.len() + self.added.len()).map(|position| &self[position])
	}

	/// How many tokens were added after the source.
	#[inline]
	pub fn added_len(&self) -> usize {
		self.added.len()
	}

	/// Drops all but the first `len` added tokens. Pass an earlier [`Self::added_len`] to undo a rejected fragment.
	pub fn truncate_added(&mut self, len: usize) {
		self.added.truncate(len);
	}
}

impl Index<usize> for Tokens<'_> {
	type Output = Cursor;

	#[inline]
	fn index(&self, position: usize) -> &Cursor {
		match self.source.get(position) {
			Some(cursor) => cursor,
			None => &self.added[position - self.source.len()],
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{EmptyAtomSet, SourceOffset};
	use css_lexer::Lexer;

	fn table<'a>(alloc: &'a Arena, source_text: &str) -> Tokens<'a> {
		let span = Span::new(SourceOffset(0), SourceOffset(source_text.len() as u32));
		Tokens::new(alloc, span, Lexer::new(&EmptyAtomSet::ATOMS, source_text))
	}

	#[test]
	fn optional_id_takes_four_bytes() {
		assert_eq!(size_of::<Option<TokenId>>(), 4);
	}

	#[test]
	fn adjusted_ids_sort_by_position() {
		let first = TokenId::from_position(0);
		let second = TokenId::from_position(1);
		let last = TokenId::from_position(MAX_TOKENS - 1);
		let first_adjusted = first.with_associated_whitespace(AssociatedWhitespaceRules::all_flags());
		let second_adjusted = second.with_sign_required().with_numeric_type_required();
		let last_adjusted = last.with_significant_whitespace(true);
		let sorted = [first, first_adjusted, second, second_adjusted, last, last_adjusted];
		assert!(sorted.is_sorted_by(|before, after| before < after));
		assert_eq!(last_adjusted.position(), MAX_TOKENS - 1);
	}

	#[test]
	fn associated_whitespace_matches_the_token_setter_and_replaces() {
		let alloc = Arena::default();
		let tokens = table(&alloc, ">:;,{}[]()§,ident,function(");
		for position in 0..tokens.source.len() {
			let id = TokenId::from_position(position);
			let plain = tokens.cursor(id);
			for bits in 1..=0b111u8 {
				let rules = AssociatedWhitespaceRules::from(bits);
				let adjusted = id
					.with_associated_whitespace(AssociatedWhitespaceRules::all_flags())
					.with_associated_whitespace(rules);
				assert_eq!(
					tokens.cursor(adjusted),
					plain.map_token(|token| token.with_associated_whitespace(rules)),
					"{plain:?} with {rules:?}"
				);
				assert_eq!(tokens.cursor(adjusted.with_associated_whitespace(AssociatedWhitespaceRules::NONE)), plain);
			}
		}
	}

	#[test]
	fn clears_associated_whitespace_on_a_premarked_cursor() {
		let alloc = Arena::default();
		let offset = SourceOffset(0);
		let token = Token::COLON.with_associated_whitespace(AssociatedWhitespaceRules::EnforceBefore);
		let tokens =
			Tokens::new(&alloc, Span::new(offset, SourceOffset(1)), core::iter::once(Cursor::new(offset, token)));
		let cleared = TokenId::from_position(0).with_associated_whitespace(AssociatedWhitespaceRules::NONE);
		assert_eq!(tokens.cursor(cleared), Cursor::new(offset, Token::COLON));
	}

	#[test]
	fn significant_whitespace_matches_the_token_setter_and_replaces() {
		let alloc = Arena::default();
		let tokens = table(&alloc, " ");
		let id = TokenId::from_position(0);
		let significant = id.with_significant_whitespace(true);
		assert!(tokens.cursor(significant).token().whitespace_is_significant());
		assert!(!tokens.cursor(id).token().whitespace_is_significant());
		assert_eq!(significant.with_significant_whitespace(false), id);
	}

	#[test]
	fn numeric_marks_match_the_token_setters_and_accumulate() {
		let alloc = Arena::default();
		let tokens = table(&alloc, "+1 1px");
		let number = TokenId::from_position(0);
		let plain = tokens.cursor(number);
		let with_sign = plain.map_token(Token::with_sign_required);
		let with_type = plain.map_token(Token::with_numeric_type_required);
		let with_both = with_sign.map_token(Token::with_numeric_type_required);
		assert_eq!(tokens.cursor(number.with_sign_required()), with_sign);
		assert_eq!(tokens.cursor(number.with_numeric_type_required()), with_type);
		assert_eq!(tokens.cursor(number.with_sign_required().with_numeric_type_required()), with_both);
		assert_eq!(tokens.cursor(number.with_numeric_type_required().with_sign_required()), with_both);

		let dimension = TokenId::from_position(2);
		assert_eq!(
			tokens.cursor(dimension.with_numeric_type_required()),
			tokens.cursor(dimension).map_token(Token::with_numeric_type_required)
		);
	}
}
