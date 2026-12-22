use crate::{Cursor, Kind, KindSet, Span, State, ToSpan, Token};

/// Represents a point during the [Parser's][crate::Parser] lifecycle; retaining state that can then be rewound.
///
/// Don't use this directly, instead retrieve a checkpoint with [Parser::checkpoint()][crate::Parser::checkpoint] and
/// rewind the parser to a checkpoint with [Parser::rewind()][crate::Parser::rewind()].
#[derive(Debug, Clone)]
pub struct ParserCheckpoint {
	pub(crate) cursor: Cursor,
	pub(crate) position: u32,
	pub(crate) errors_pos: u32,
	pub(crate) trivia_pos: u32,
	pub(crate) skip: KindSet,
	pub(crate) stop: KindSet,
	pub(crate) state: State,
}

impl From<ParserCheckpoint> for Cursor {
	fn from(value: ParserCheckpoint) -> Self {
		value.cursor
	}
}

impl From<ParserCheckpoint> for Token {
	fn from(value: ParserCheckpoint) -> Self {
		value.cursor.token()
	}
}

impl From<ParserCheckpoint> for Kind {
	fn from(value: ParserCheckpoint) -> Self {
		value.cursor.token().kind()
	}
}

impl ToSpan for ParserCheckpoint {
	fn to_span(&self) -> Span {
		self.cursor.span()
	}
}
