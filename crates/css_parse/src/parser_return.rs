use crate::{Cursor, CursorInterleaveSink, CursorSink, Diagnostic, ToCursors, Vec};

#[derive(Debug)]
pub struct ParserReturn<'a, T>
where
	T: ToCursors,
{
	pub output: Option<T>,
	pub source_text: &'a str,
	pub errors: Vec<'a, Diagnostic>,
	/// Skipped cursors in source order.
	trivia: Vec<'a, Cursor>,
	/// Exclusive end index and following cursor for each trivia run.
	trivia_runs: Vec<'a, (u32, Cursor)>,
	with_trivia: bool,
}

impl<'a, T: ToCursors> ParserReturn<'a, T> {
	pub(crate) fn new(
		output: Option<T>,
		source_text: &'a str,
		errors: Vec<'a, Diagnostic>,
		trivia: Vec<'a, Cursor>,
		trivia_runs: Vec<'a, (u32, Cursor)>,
	) -> Self {
		Self { output, source_text, errors, trivia, trivia_runs, with_trivia: false }
	}

	pub fn with_trivia(mut self) -> Self {
		self.with_trivia = true;
		self
	}
}

impl<T: ToCursors> ToCursors for ParserReturn<'_, T> {
	fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
		if let Some(output) = &self.output {
			let eof_offset = css_lexer::SourceOffset(self.source_text.len() as u32);
			let eof_cursor = crate::Cursor::new(eof_offset, css_lexer::Token::EOF);

			if self.with_trivia {
				let mut sink = CursorInterleaveSink::new(s, &self.trivia, &self.trivia_runs, eof_offset);
				ToCursors::to_cursors(output, &mut sink);
				sink.append(eof_cursor);
			} else {
				ToCursors::to_cursors(output, s);
				s.append(eof_cursor);
			}
		}
	}
}
