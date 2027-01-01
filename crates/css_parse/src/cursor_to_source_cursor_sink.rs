use crate::{Cursor, CursorSink, SourceCursor, SourceCursorSink, TokenId, Tokens};
use std::alloc::Allocator;

/// This is a [CursorSink] that wraps a [SourceCursorSink], and pairs each [Cursor] with its text from `source` before
/// passing it on. `tokens` must be the table which the nodes written to this sink were parsed with.
pub struct CursorToSourceCursorSink<'a, 't, T: SourceCursorSink<'a>> {
	tokens: &'t Tokens<'t>,
	source: &'a str,
	sink: T,
}

impl<'a, 't, T: SourceCursorSink<'a>> CursorToSourceCursorSink<'a, 't, T> {
	pub fn new(tokens: &'t Tokens<'t>, source: &'a str, sink: T) -> Self {
		Self { tokens, source, sink }
	}
}

impl<'a, T: SourceCursorSink<'a>> CursorSink for CursorToSourceCursorSink<'a, '_, T> {
	fn append(&mut self, cursor: Cursor) {
		self.sink.append(SourceCursor::from(cursor, cursor.str_slice(self.source)))
	}

	#[inline]
	fn cursor(&self, id: TokenId) -> Cursor {
		self.tokens.cursor(id)
	}

	fn append_trivia(&mut self, cursor: Cursor) {
		self.sink.append_trivia(SourceCursor::from(cursor, cursor.str_slice(self.source)))
	}
}

impl<'a> SourceCursorSink<'a> for String {
	fn append(&mut self, c: SourceCursor<'a>) {
		let _ = c.write_to(self);
	}
}

impl<'a, 'alloc, A: Allocator> SourceCursorSink<'a> for crate::String<'alloc, A> {
	fn append(&mut self, c: SourceCursor<'a>) {
		let _ = c.write_to(self);
	}
}

impl<'a, T: SourceCursorSink<'a> + ?Sized> SourceCursorSink<'a> for &mut T {
	fn append(&mut self, c: SourceCursor<'a>) {
		(**self).append(c)
	}

	fn append_trivia(&mut self, c: SourceCursor<'a>) {
		(**self).append_trivia(c)
	}
}

#[cfg(test)]
mod test {
	use super::*;
	use crate::Arena;
	use crate::{ComponentValues, EmptyAtomSet, Parser, ToCursors};
	use css_lexer::Lexer;

	#[test]
	fn test_source_cursor_sink_for_string() {
		let source_text = "black white";
		let alloc = Arena::default();
		let mut str = String::new();
		let lexer = Lexer::new(&EmptyAtomSet::ATOMS, source_text);
		let result = Parser::new(&alloc, source_text, lexer).parse_entirely::<ComponentValues>();
		let mut transform = CursorToSourceCursorSink::new(&result.tokens, source_text, &mut str);
		result.output.unwrap().to_cursors(&mut transform);
		assert_eq!(str, "black white");
	}

	#[test]
	fn test_source_cursor_sink_for_arena_string() {
		let source_text = "black white";
		let alloc = crate::Arena::default();
		let mut str = crate::String::new_in(&alloc);
		{
			let lexer = Lexer::new(&EmptyAtomSet::ATOMS, source_text);
			let result = Parser::new(&alloc, source_text, lexer).parse_entirely::<ComponentValues>();
			let mut transform = CursorToSourceCursorSink::new(&result.tokens, source_text, &mut str);
			result.output.unwrap().to_cursors(&mut transform);
		}
		assert_eq!(str, "black white");
	}

	#[test]
	fn writes_the_text_of_a_token_from_its_id() {
		let source_text = "black white";
		let alloc = Arena::default();
		let mut parser = Parser::new(&alloc, source_text, Lexer::new(&EmptyAtomSet::ATOMS, source_text));
		parser.advance();
		let (white, _) = parser.advance();
		let mut written = String::new();
		let mut sink = CursorToSourceCursorSink::new(parser.tokens(), source_text, &mut written);
		let cursor = sink.cursor(white);
		sink.append(cursor);
		assert_eq!(written, "white");
	}
}
