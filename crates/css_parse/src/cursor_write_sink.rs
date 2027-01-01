use crate::{Kind, SourceCursor, SourceCursorSink, Token};
use core::fmt::{Result, Write};

/// This is a [SourceCursorSink] that wraps a Writer (`impl fmt::Write`) and on each [SourceCursorSink::append()] call,
/// will write the text of the given [SourceCursor] into the given Writer. This is useful as way to turn Cursors into
/// Strings or [u8]s (or files or whatever else implements [Write]).
pub struct CursorWriteSink<'a, T: Write> {
	writer: T,
	last: Option<SourceCursor<'a>>,
	unclosed: Option<&'static str>,
	last_escaped_cr: bool,
	err: Result,
}

impl<'a, T: Write> CursorWriteSink<'a, T> {
	pub fn new(writer: T) -> Self {
		Self { writer, last: None, unclosed: None, last_escaped_cr: false, err: Ok(()) }
	}

	fn write(&mut self, c: SourceCursor<'a>) -> Result {
		self.err?;
		let str = c.source();
		if let Some(last) = self.last {
			let token = last.token();
			let adjacent_in_source = !token.is_synthetic()
				&& last.cursor().end_offset() == c.cursor().offset()
				&& last.source().as_bytes().as_ptr_range().end == str.as_ptr();
			let ends_at_newline = token == Kind::BadString || (token == Kind::Delim && token.char() == Some('\\'));
			if (!adjacent_in_source || (ends_at_newline && c.token().is_synthetic()))
				&& (ends_at_newline || token.needs_separator_for(c.token()))
			{
				let line_end = if self.last_escaped_cr { '\x0C' } else { '\n' };
				self.writer.write_char(if ends_at_newline { line_end } else { ' ' })?;
			}
		}
		self.last = Some(c);
		if c.token().is_synthetic() {
			if let Some(close) = self.unclosed.take() {
				self.writer.write_str(close)?;
			}
			if let Some(char) = c.token().char() {
				self.writer.write_char(char)?;
			}
			return Ok(());
		}
		self.last_escaped_cr = c.token() == Kind::BadString && str.ends_with('\r');
		if !str.is_empty() && c.token() != Kind::Delim {
			self.unclosed = Self::unclosed(c.token(), str);
		}
		self.writer.write_str(str)?;
		Ok(())
	}

	pub(crate) fn unclosed(token: Token, str: &str) -> Option<&'static str> {
		let escape_at_end = str.bytes().rev().take_while(|&byte| byte == b'\\').count() % 2 == 1;
		match token.kind() {
			Kind::String if !token.has_close_quote() => Some(match (token.quote_style(), escape_at_end) {
				(css_lexer::QuoteStyle::Double, false) => "\"",
				(css_lexer::QuoteStyle::Double, true) => "\n\"",
				(_, false) => "'",
				(_, true) => "\n'",
			}),
			Kind::Url | Kind::BadUrl if escape_at_end => Some("\u{FFFD})"),
			Kind::Url if !token.url_has_closing_paren() => Some(")"),
			Kind::BadUrl
				if str
					.strip_suffix(')')
					.is_none_or(|rest| rest.bytes().rev().take_while(|&byte| byte == b'\\').count() % 2 == 1) =>
			{
				Some(")")
			}
			Kind::Comment if str.starts_with("/*") && (str.len() < 4 || !str.ends_with("*/")) => Some("*/"),
			Kind::Comment => None,
			_ if escape_at_end => Some("\u{FFFD}"),
			_ => None,
		}
	}
}

impl<'a, T: Write> SourceCursorSink<'a> for CursorWriteSink<'a, T> {
	fn append(&mut self, cursor: SourceCursor<'a>) {
		self.err = self.write(cursor);
	}
}

#[cfg(test)]
mod test {
	use super::*;
	use crate::Arena;
	use crate::{ComponentValues, Cursor, CursorSink, CursorToSourceCursorSink, EmptyAtomSet, Parser, ToCursors};
	use css_lexer::Lexer;

	#[test]
	fn test() {
		let source_text = "foo{bar:baz();}";
		let alloc = Arena::default();
		let mut str = String::new();
		let mut stream = CursorToSourceCursorSink::new(source_text, CursorWriteSink::new(&mut str));
		let lexer = Lexer::new(&EmptyAtomSet::ATOMS, source_text);
		let mut parser = Parser::new(&alloc, source_text, lexer);
		parser.parse_entirely::<ComponentValues>().output.unwrap().to_cursors(&mut stream);
		assert_eq!(str, "foo{bar:baz();}");
	}

	#[test]
	fn backslash_delim_separator_is_not_an_escape() {
		let source_text = "\\\n";
		let mut str = String::new();
		let mut stream = CursorToSourceCursorSink::new(source_text, CursorWriteSink::new(&mut str));
		let backslash = Token::BACKSLASH.with_associated_whitespace(crate::AssociatedWhitespaceRules::EnforceAfter);
		CursorSink::append(&mut stream, Cursor::new(css_lexer::SourceOffset(0), backslash));
		CursorSink::append(&mut stream, Cursor::new(css_lexer::SourceOffset(2), Token::EOF));
		assert_eq!(str, "\\\n");
	}

	#[test]
	fn backslash_delim_before_synthetic_closer_keeps_its_newline() {
		let source_text = "\\\n";
		let mut str = String::new();
		let mut stream = CursorToSourceCursorSink::new(source_text, CursorWriteSink::new(&mut str));
		CursorSink::append(&mut stream, Cursor::new(css_lexer::SourceOffset(0), Token::BACKSLASH));
		CursorSink::append(&mut stream, Cursor::new(css_lexer::SourceOffset(2), Token::dummy(Kind::RightCurly)));
		assert_eq!(str, "\\\n}");
	}

	#[test]
	fn bad_string_keeps_its_newline() {
		let source_text = "'a\nb";
		let mut str = String::new();
		let mut stream = CursorToSourceCursorSink::new(source_text, CursorWriteSink::new(&mut str));
		for cursor in Lexer::new(&EmptyAtomSet::ATOMS, source_text).filter(|cursor| cursor.token() != Kind::Whitespace)
		{
			CursorSink::append(&mut stream, cursor);
		}
		assert_eq!(str, "'a\nb");
	}

	#[test]
	fn bad_string_at_eof_keeps_its_newline() {
		let source_text = "'a\n";
		let mut str = String::new();
		let mut stream = CursorToSourceCursorSink::new(source_text, CursorWriteSink::new(&mut str));
		for cursor in Lexer::new(&EmptyAtomSet::ATOMS, source_text).filter(|cursor| cursor.token() != Kind::Whitespace)
		{
			CursorSink::append(&mut stream, cursor);
		}
		CursorSink::append(&mut stream, Cursor::new(css_lexer::SourceOffset(3), Token::EOF));
		assert_eq!(str, "'a\n");
	}

	#[test]
	fn bad_string_after_escaped_cr_does_not_form_crlf() {
		let source_text = "'a\\\r\x0Cb";
		let mut str = String::new();
		let mut stream = CursorToSourceCursorSink::new(source_text, CursorWriteSink::new(&mut str));
		for cursor in Lexer::new(&EmptyAtomSet::ATOMS, source_text).filter(|cursor| cursor.token() != Kind::Whitespace)
		{
			CursorSink::append(&mut stream, cursor);
		}
		assert_eq!(str, "'a\\\r\x0Cb");
	}

	#[test]
	fn source_adjacent_tokens_stay_adjacent() {
		let source_text = "\\3.02xl";
		let mut str = String::new();
		let mut stream = CursorToSourceCursorSink::new(source_text, CursorWriteSink::new(&mut str));
		for cursor in Lexer::new(&EmptyAtomSet::ATOMS, source_text) {
			CursorSink::append(&mut stream, cursor);
		}
		assert_eq!(str, "\\3.02xl");
	}

	#[test]
	fn tokens_of_separate_texts_are_not_adjacent() {
		let mut str = String::new();
		let mut sink = CursorWriteSink::new(&mut str);
		for source_text in ["a", " b"] {
			let ident =
				Lexer::new(&EmptyAtomSet::ATOMS, source_text).find(|cursor| cursor.token() == Kind::Ident).unwrap();
			sink.append(SourceCursor::from(ident, ident.str_slice(source_text)));
		}
		assert_eq!(str, "a b");
	}
}
