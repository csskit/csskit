use crate::{Arena, Cursor, Span, Token, Vec};
use std::ops::Index;

/// How many bytes of source text to expect per token when reserving a table. Stylesheets average between three and six,
/// so few tables have to grow.
const SOURCE_BYTES_PER_TOKEN: usize = 3;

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
	pub fn new(alloc: &'a Arena, span: Span, cursors: impl Iterator<Item = Cursor>) -> Self {
		let mut source = Vec::with_capacity_in(span.len() as usize / SOURCE_BYTES_PER_TOKEN + 1, alloc);
		source.extend(cursors);
		source.push(Cursor::new(span.end(), Token::EOF));
		source.shrink_to_fit();
		Self { source, added: Vec::new_in(alloc) }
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
		start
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
