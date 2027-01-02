use super::prelude::*;
use crate::{SourceCursor, SourceOffset, Token, TokenId};

/// This trait provides the generic `impl` that [ToCursors][crate::ToCursors] can use. This provides just enough API
/// surface for nodes to put the cursors they represent into some buffer which can later be read, the details of which
/// are elided.
pub trait CursorSink {
	fn append(&mut self, c: Cursor);

	/// The cursor of the token which `id` stands for, for a node which holds ids to [append][CursorSink::append].
	///
	/// A sink looks this up in the [Tokens][crate::Tokens] table which the nodes written to it were parsed with. One which
	/// ignores the cursors appended to it can return any.
	fn cursor(&self, id: TokenId) -> Cursor;

	/// Appends a cursor skipped by the parser and retained for round-trip output.
	fn append_trivia(&mut self, c: Cursor) {
		self.append(c);
	}

	/// Notes the place of a node which has no cursors. Only a sink which wants positions needs it.
	fn empty_at(&mut self, _offset: SourceOffset) {}

	/// Returns `true` when the sink only needs the outer bounds of a delimited block, not its contents.
	///
	/// Nodes may only skip interior cursors when they unconditionally emit both bounding outer cursors (including on
	/// recovery) and every interior cursor lies within those bounds.
	#[inline]
	fn skip_bounded(&self) -> bool {
		false
	}
}

pub trait SourceCursorSink<'a> {
	fn append(&mut self, c: SourceCursor<'a>);

	/// Appends a source cursor skipped by the parser and retained for output.
	fn append_trivia(&mut self, c: SourceCursor<'a>) {
		self.append(c);
	}
}

const SEPARATOR: Cursor = Cursor::dummy(Token::SPACE);

impl<'a, A: Allocator> SourceCursorSink<'a> for Vec<'a, SourceCursor<'a>, A> {
	fn append(&mut self, c: SourceCursor<'a>) {
		// If two adjacent cursors which could not be re-tokenized in the same way if they were written out adjacently occur
		// then they should be separated by some token.
		if let Some(last) = self.last()
			&& last.token().needs_separator_for(c.token())
		{
			self.push(SourceCursor::from(SEPARATOR, " "));
		}
		self.push(c)
	}
}

#[cfg(test)]
mod test {
	use super::*;
	use crate::Arena;
	use crate::{ComponentValues, EmptyAtomSet, Parser};
	use css_lexer::Lexer;

	impl<'a> CursorSink for Vec<'a, Cursor> {
		fn append(&mut self, cursor: Cursor) {
			self.push(cursor);
		}

		fn cursor(&self, _: TokenId) -> Cursor {
			unimplemented!("a Vec has no token table")
		}
	}

	#[test]
	fn test_source_cursor_sink_for_vec() {
		use std::fmt::Write;
		let source_text = "black white";
		let alloc = Arena::default();
		let mut stream = Vec::new_in(&alloc);
		let lexer = Lexer::new(&EmptyAtomSet::ATOMS, source_text);
		let mut parser = Parser::new(&alloc, source_text, lexer);
		parser.parse_entirely::<ComponentValues>().to_source_cursors(&mut stream);
		let mut str = String::new();
		for cursor in stream {
			write!(&mut str, "{cursor}").unwrap();
		}
		assert_eq!(str, "black white");
	}
}
