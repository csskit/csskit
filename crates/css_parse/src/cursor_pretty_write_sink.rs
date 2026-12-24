use crate::{
	AssociatedWhitespaceRules, Cursor, CursorSink, CursorWriteSink, Kind, KindSet, QuoteStyle, SourceCursor,
	SourceCursorSink, Token, Whitespace,
};

/// This is a [CursorSink] that wraps a sink (`impl SourceCursorSink`) and on each [CursorSink::append()] call, will write
/// the contents of the cursor [Cursor] given into the given Writer - using the given `&'a str` as the original source.
/// This also attempts to write additional newlines and indentation into the Writer to create a more aesthetically
/// pleasing output. It can be used as a light-weight formatter for ToCursors structs.
pub struct CursorPrettyWriteSink<'a, T: SourceCursorSink<'a>> {
	source_text: &'a str,
	sink: T,
	last_token: Option<Token>,
	after_percentage: bool,
	after_escaped_cr: bool,
	indent_level: u32,
	expand_tab: Option<u8>,
	quotes: QuoteStyle,
	unclosed: Option<&'static str>,
	trivia_gap: Whitespace,
	comment_is_statement: bool,
}

const SPACE_AFTER_KINDSET: KindSet = KindSet::new(&[Kind::Comma]);
const SPACE_BEFORE_KINDSET: KindSet = KindSet::new(&[Kind::LeftCurly]);
const NEWLINE_AFTER_KINDSET: KindSet = KindSet::new(&[Kind::LeftCurly, Kind::RightCurly, Kind::Semicolon]);
const INCREASE_INDENT_LEVEL_KINDSET: KindSet = KindSet::new(&[Kind::LeftCurly]);
const DECREASE_INDENT_LEVEL_KINDSET: KindSet = KindSet::new(&[Kind::RightCurly]);

impl<'a, T: SourceCursorSink<'a>> CursorPrettyWriteSink<'a, T> {
	pub fn new(source_text: &'a str, sink: T, expand_tab: Option<u8>, quotes: QuoteStyle) -> Self {
		Self {
			source_text,
			sink,
			last_token: None,
			after_percentage: false,
			after_escaped_cr: false,
			indent_level: 0,
			expand_tab,
			quotes,
			unclosed: None,
			trivia_gap: Whitespace::none(),
			comment_is_statement: false,
		}
	}

	fn space_before(&self, first: Token, second: Token) -> bool {
		(first.needs_separator_for(second)
			&& !(self.after_percentage
				&& second.char() == Some('-')
				&& second != AssociatedWhitespaceRules::EnforceBefore))
			|| (second != Kind::Whitespace
				&& second != '='
				&& (first == SPACE_AFTER_KINDSET || first == '>' || first == '<'))
	}

	fn space_after(first: Token, second: Token) -> bool {
		// It's a kind which might like some space around it.
		first != Kind::Whitespace
			&& first != AssociatedWhitespaceRules::BanAfter
			&& (second == SPACE_BEFORE_KINDSET || second == '>' || second == '<')
	}

	fn newline_after(first: Token, second: Token) -> bool {
		!(
			// Don't create a newline for kinds that don't need one!
			first != NEWLINE_AFTER_KINDSET ||
			// Don't create a newline between `{}` with no inner content.
			first == '{' && second == '}'
		)
	}

	fn newline_between(&self, last: Token, token: Token, gap: Whitespace) -> bool {
		if token == Kind::Comment {
			gap.contains(Whitespace::Newline) || last == '{'
		} else if last == Kind::Comment {
			token != Kind::Whitespace
				&& token != Kind::LeftCurly
				&& (self.comment_is_statement || gap.contains(Whitespace::Newline))
		} else {
			Self::newline_after(last, token)
		}
	}

	fn space_between(&self, last: Token, token: Token, gap: Whitespace) -> bool {
		let has_gap = gap != Whitespace::none();
		let beside_comment =
			(token == Kind::Comment && (has_gap || self.comment_is_statement)) || (last == Kind::Comment && has_gap);
		(beside_comment && last != Kind::Whitespace && token != Kind::Whitespace)
			|| self.space_before(last, token)
			|| Self::space_after(last, token)
	}

	fn write(&mut self, c: SourceCursor<'a>) {
		let token = c.token();
		if token == INCREASE_INDENT_LEVEL_KINDSET {
			self.indent_level += 1;
		} else if token == DECREASE_INDENT_LEVEL_KINDSET && self.indent_level > 0 {
			self.indent_level -= 1;
		}
		if token.is_synthetic()
			&& let Some(close) = self.unclosed.take()
		{
			let offset = c.cursor().offset();
			if close.starts_with('\u{FFFD}') {
				self.sink.append(SourceCursor::from(Cursor::new(offset, Token::REPLACEMENT_CHARACTER), "\u{FFFD}"));
			}
			self.sink.append(SourceCursor::from(Cursor::new(offset, Token::RIGHT_PAREN), ")"));
		} else if token != Kind::Whitespace {
			self.unclosed = match token.kind() {
				Kind::Url | Kind::BadUrl => CursorWriteSink::<String>::unclosed(token, c.source()),
				_ => None,
			};
		}
		let gap = std::mem::replace(&mut self.trivia_gap, Whitespace::none());
		if token == Kind::Comment && self.last_token.is_none_or(|last| last != Kind::Comment) {
			self.comment_is_statement = self.last_token.is_none_or(|last| last == NEWLINE_AFTER_KINDSET);
		}
		if token == Kind::Comment && CursorWriteSink::<String>::unclosed(token, c.source()).is_some() {
			self.comment_is_statement = false;
		}
		if let Some(last) = self.last_token {
			let last_needs_newline = last == Kind::BadString || (last == Kind::Delim && last.char() == Some('\\'));
			if last_needs_newline && token == Kind::Whitespace {
				return;
			}
			let newline = last_needs_newline || self.newline_between(last, token, gap);
			if newline {
				self.sink.append(if self.after_escaped_cr { SourceCursor::FORM_FEED } else { SourceCursor::NEWLINE });
			}
			if newline || last == Kind::Whitespace && last.whitespace_style() == Whitespace::Newline {
				let (c, count) = if let Some(len) = self.expand_tab {
					(SourceCursor::SPACE, self.indent_level.saturating_mul(len as u32))
				} else {
					(SourceCursor::TAB, self.indent_level)
				};
				for _ in 0..count {
					self.sink.append(c);
				}
			} else if self.space_between(last, token, gap) {
				self.sink.append(SourceCursor::SPACE);
			}
		}
		self.last_token = Some(token);
		self.after_percentage = c.is_percentage();
		self.after_escaped_cr = token == Kind::BadString && c.source().ends_with('\r');
		if c.token() == Kind::String && self.quotes.as_char().is_none_or(|q| !c.source().contains(q)) {
			self.sink.append(c.with_quotes(self.quotes))
		} else {
			self.sink.append(c);
		}
	}
}

impl<'a, T: SourceCursorSink<'a>> CursorSink for CursorPrettyWriteSink<'a, T> {
	fn append(&mut self, c: Cursor) {
		self.write(SourceCursor::from(c, c.str_slice(self.source_text)))
	}

	fn append_trivia(&mut self, c: Cursor) {
		if c == Kind::Whitespace {
			self.trivia_gap |= c.token().whitespace_style();
		} else if c != Kind::Semicolon {
			CursorSink::append(self, c);
		}
	}
}

impl<'a, T: SourceCursorSink<'a>> SourceCursorSink<'a> for CursorPrettyWriteSink<'a, T> {
	fn append(&mut self, c: SourceCursor<'a>) {
		self.write(c)
	}
}

#[cfg(test)]
mod test {
	use super::*;
	use crate::Arena;
	use crate::ToCursors;
	use crate::{ComponentValues, EmptyAtomSet, Parser};
	use css_lexer::Lexer;

	macro_rules! assert_format {
		($struct: ident, $before: literal, $after: literal) => {
			let source_text = $before;
			let alloc = Arena::default();
			let mut sink = String::new();
			let mut stream = CursorPrettyWriteSink::new(source_text, &mut sink, None, QuoteStyle::Double);
			let lexer = Lexer::new(&EmptyAtomSet::ATOMS, source_text);
			let mut parser = Parser::new(&alloc, source_text, lexer);
			parser.parse_entirely::<$struct>().output.unwrap().to_cursors(&mut stream);
			assert_eq!(sink, $after.trim());
		};
		($before: literal, $after: literal) => {
			let source_text = $before;
			let alloc = Arena::default();
			let mut sink = String::new();
			let mut stream = CursorPrettyWriteSink::new(source_text, &mut sink, None, QuoteStyle::Double);
			let lexer = Lexer::new(&EmptyAtomSet::ATOMS, source_text);
			let mut parser = Parser::new(&alloc, source_text, lexer);
			parser.parse_entirely::<ComponentValues>().output.unwrap().to_cursors(&mut stream);
			assert_eq!(sink, $after.trim());
		};
	}

	#[test]
	fn test_basic() {
		assert_format!(
			"foo{bar: baz();}",
			r#"
foo {
	bar: baz();
}
"#
		);
	}

	#[test]
	fn test_does_not_repeat_whitespace() {
		assert_format!(
			"foo {bar: baz();}",
			r#"
foo {
	bar: baz();
}
"#
		);
	}

	#[test]
	fn test_can_handle_nested_curlies() {
		assert_format!(
			"foo {bar{baz{bing{}}}}",
			r#"
foo {
	bar {
		baz {
			bing {}
		}
	}
}
"#
		);
	}

	#[test]
	fn test_does_not_ignore_whitespace_in_selectors() {
		assert_format!("div dialog:modal>td p a", "div dialog:modal > td p a");
	}

	#[test]
	fn test_does_normalizes_quotes() {
		assert_format!(
			"foo[attr='bar']{baz:'bing';}",
			r#"
foo[attr="bar"] {
	baz:"bing";
}
"#
		);
	}

	#[test]
	fn test_keeps_quotes_when_swap_needs_escapes() {
		assert_format!("a{b:'\"';c:'x\\'\"';}", "a {\n\tb:'\"';\n\tc:'x\\'\"';\n}");
	}

	#[test]
	fn test_ends_backslash_delim_with_newline() {
		assert_format!("a{b:\\\n}", "a {\n\tb:\\\n}");
		assert_format!("a{b:\\\n  c}", "a {\n\tb:\\\n\tc}");
	}

	#[test]
	fn test_keeps_sign_delims_adjacent() {
		assert_format!("a{b:calc(1%- 1px - 1px)}", "a {\n\tb:calc(1%- 1px - 1px)}");
		assert_format!("a{b:calc(1% ++ 1px)}", "a {\n\tb:calc(1% ++ 1px)}");
		assert_format!("a{b:calc(1px +1px)}", "a {\n\tb:calc(1px +1px)}");
	}

	#[test]
	fn test_keeps_range_operators_adjacent() {
		assert_format!("@media(width<=1px){}", "@media(width <=1px) {}");
		assert_format!("@media(width>=1px){}", "@media(width >=1px) {}");
		assert_format!("div>td", "div > td");
	}

	#[test]
	fn test_closes_unclosed_url_before_inserted_closer() {
		assert_format!("a{b:url(x ", "a {\n\tb:url(x )}");
		assert_format!("a{b:url(x\n", "a {\n\tb:url(x\n)}");
		assert_format!("a{b:url(x", "a {\n\tb:url(x)}");
		assert_format!("a{b:url(x\\", "a {\n\tb:url(x\\\u{FFFD})}");
	}

	#[test]
	fn test_indents_past_u8_nesting() {
		std::thread::Builder::new()
			.stack_size(256 << 20)
			.spawn(|| {
				let source_text = "a{".repeat(300);
				let alloc = Arena::default();
				let mut sink = String::new();
				let mut stream = CursorPrettyWriteSink::new(&source_text, &mut sink, Some(4), QuoteStyle::Double);
				let lexer = Lexer::new(&EmptyAtomSet::ATOMS, &source_text);
				let mut parser = Parser::new(&alloc, &source_text, lexer);
				parser.parse_entirely::<ComponentValues>().output.unwrap().to_cursors(&mut stream);
				assert!(sink.contains(&format!("\n{}a {{", " ".repeat(299 * 4))));
			})
			.unwrap()
			.join()
			.unwrap();
	}
}
