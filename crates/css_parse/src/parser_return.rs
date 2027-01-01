use crate::{
	CursorInterleaveSink, CursorSink, CursorToSourceCursorSink, Diagnostic, SourceCursorSink, ToCursors, Tokens,
	TriviaRun, Vec,
};

/// A position in a parse result's trivia, shared across successive node writes.
#[derive(Clone, Copy)]
pub struct OutputTrivia<'a> {
	runs: &'a [TriviaRun],
	end: crate::SourceOffset,
	passed: usize,
	enabled: bool,
}

impl OutputTrivia<'_> {
	/// Include trivia even if the parse result has not yet enabled it for output.
	pub fn with_trivia(mut self) -> Self {
		self.enabled = true;
		self
	}

	/// Writes the next node using the token table of the same parse result.
	pub fn write(&mut self, tokens: &Tokens, node: &impl ToCursors, sink: &mut impl CursorSink) {
		if !self.enabled {
			node.to_cursors(sink);
			return;
		}
		let mut interleave = CursorInterleaveSink::new(sink, tokens, self.runs, self.end);
		interleave.passed = self.passed;
		node.to_cursors(&mut interleave);
		self.passed = interleave.passed;
	}
}

#[derive(Debug)]
pub struct ParserReturn<'a, T>
where
	T: ToCursors,
{
	pub output: Option<T>,
	pub source_text: &'a str,
	/// The whole table the parser read from: every token of `source_text`, after any tokens the table already held.
	/// Trivia is written by reading it from here, so an edit must keep these tokens in place.
	pub tokens: Tokens<'a>,
	pub errors: Vec<'a, Diagnostic>,
	output_text: Option<&'a str>,
	/// Skipped tokens in source order.
	trivia: &'a [TriviaRun],
	with_trivia: bool,
}

impl<'a, T: ToCursors> ParserReturn<'a, T> {
	pub(crate) fn new(
		output: Option<T>,
		source_text: &'a str,
		tokens: Tokens<'a>,
		errors: Vec<'a, Diagnostic>,
		trivia: Vec<'a, TriviaRun>,
	) -> Self {
		Self { output, source_text, tokens, errors, output_text: None, trivia: trivia.into_slice(), with_trivia: false }
	}

	pub fn with_trivia(mut self) -> Self {
		self.with_trivia = true;
		self
	}

	/// Replays the same trivia as full-tree output when writing individual nodes in source order.
	pub fn output_trivia(&self) -> OutputTrivia<'a> {
		OutputTrivia {
			runs: self.trivia,
			end: crate::SourceOffset(self.source_text.len() as u32),
			passed: 0,
			enabled: self.with_trivia,
		}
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
				let mut sink = CursorInterleaveSink::new(s, &self.tokens, self.trivia, eof_offset);
				ToCursors::to_cursors(output, &mut sink);
				sink.append(eof_cursor);
			} else {
				ToCursors::to_cursors(output, s);
				s.append(eof_cursor);
			}
		}
	}
}
