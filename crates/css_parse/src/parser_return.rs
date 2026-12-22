use crate::{
	Cursor, CursorInterleaveSink, CursorSink, CursorToSourceCursorSink, Diagnostic, SourceCursorSink, ToCursors,
	Tokens, Vec,
};

#[derive(Debug)]
pub struct ParserReturn<'a, T>
where
	T: ToCursors,
{
	pub output: Option<T>,
	pub source_text: &'a str,
	/// The whole table the parser read from: every token of `source_text`, including those in `trivia`, after any
	/// tokens the table already held.
	pub tokens: Tokens<'a>,
	pub errors: Vec<'a, Diagnostic>,
	output_text: Option<&'a str>,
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
		tokens: Tokens<'a>,
		errors: Vec<'a, Diagnostic>,
		trivia: Vec<'a, Cursor>,
		trivia_runs: Vec<'a, (u32, Cursor)>,
	) -> Self {
		Self { output, source_text, tokens, errors, output_text: None, trivia, trivia_runs, with_trivia: false }
	}

	pub fn with_trivia(mut self) -> Self {
		self.with_trivia = true;
		self
	}

	/// Returns the backing text for output cursors, including text added by edits.
	fn output_text(&self) -> &'a str {
		self.output_text.unwrap_or(self.source_text)
	}

	/// Emits text-backed cursors, including trivia when enabled.
	pub fn to_source_cursors(&self, sink: &mut (impl SourceCursorSink<'a> + ?Sized)) {
		self.to_cursors(&mut CursorToSourceCursorSink::new(self.output_text(), sink));
	}

	/// Edits the tree and updates its backing text. The returned text must retain the input text as a prefix.
	pub fn edit<R>(
		&mut self,
		edit: impl FnOnce(&mut T, &'a str, &mut Tokens<'a>) -> (R, Option<&'a str>),
	) -> Option<R> {
		let text = self.output_text();
		let (result, appended) = edit(self.output.as_mut()?, text, &mut self.tokens);
		if let Some(appended) = appended {
			self.output_text = Some(appended);
		}
		Some(result)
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
