use crate::{
	Arena, Cursor, Diagnostic, Feature, Kind, KindSet, ParserCheckpoint, ParserReturn, Result, SourceOffset, Span,
	ToCursors, Token, TokenId, Tokens, TriviaRun, Vec,
	traits::{Parse, ParseInfallible, Peek},
};
use atom_set::{AtomSet, DynAtomSet};
use bitmask_enum::bitmask;
use css_lexer::SourceCursor;
use std::{iter, mem};

#[derive(Debug)]
pub struct Parser<'a> {
	pub(crate) source_text: &'a str,

	base_offset: u32,

	tokens: Tokens<'a>,
	position: usize,

	#[allow(dead_code)]
	pub(crate) features: Feature,

	pub(crate) errors: Vec<'a, Diagnostic>,

	pub(crate) trivia: Vec<'a, TriviaRun>,

	pub(crate) state: State,

	pub(crate) alloc: &'a Arena,

	skip: KindSet,

	stop: KindSet,

	/// Nesting depth of substitution functions (`var()`, `env()`, etc.) currently being parsed.
	/// Guards against stack overflow from deeply-nested fallbacks like `var(--a, var(--a, ...))`.
	substitution_depth: u8,

	#[cfg(debug_assertions)]
	pub(crate) last_cursor: Option<Cursor>,
}

#[bitmask(u8)]
#[bitmask_config(vec_debug)]
#[derive(Default)]
pub enum State {
	Nested = 0b0000_0001,
	/// Disallow relative selectors (:has). Set when inside :has() since nested :has() is invalid.
	DisallowRelativeSelector = 0b0000_0010,
	/// Set while parsing a `ComponentValues` list nested in a function or simple block.
	NestedComponentValues = 0b0000_0100,
	/// Set when a nested `ComponentValues` list saw whitespace after a colon.
	WhitespaceAfterColon = 0b0000_1000,
}

impl<'a> Parser<'a> {
	/// Create a new parser with an iterator over cursors
	pub fn new(alloc: &'a Arena, source_text: &'a str, cursors: impl Iterator<Item = Cursor>) -> Self {
		let span = Span::new(SourceOffset(0), SourceOffset(source_text.len() as u32));
		Self::over_table(alloc, Tokens::new(alloc, span, cursors), source_text)
	}

	/// Parses `source_text` against an existing table: its `cursors` and an EOF are appended after everything in
	/// `tokens`, and the parser reads only those.
	///
	/// The first byte of `source_text` sits at `base_offset`, so `cursors` take offsets from `base_offset` rather than
	/// from zero.
	pub fn with_tokens(
		alloc: &'a Arena,
		mut tokens: Tokens<'a>,
		source_text: &'a str,
		base_offset: SourceOffset,
		cursors: impl Iterator<Item = Cursor>,
	) -> Self {
		let span = Span::new(base_offset, SourceOffset(base_offset.0 + source_text.len() as u32));
		let position = tokens.add_fragment(span, cursors);
		Self { base_offset: base_offset.0, position, ..Self::over_table(alloc, tokens, source_text) }
	}

	fn over_table(alloc: &'a Arena, tokens: Tokens<'a>, source_text: &'a str) -> Self {
		Self {
			source_text,
			base_offset: 0,
			tokens,
			position: 0,
			features: Feature::none(),
			errors: Vec::new_in(alloc),
			trivia: Vec::new_in(alloc),
			state: State::none(),
			skip: KindSet::TRIVIA,
			stop: KindSet::NONE,
			substitution_depth: 0,
			alloc,
			#[cfg(debug_assertions)]
			last_cursor: None,
		}
	}

	pub fn with_features(mut self, features: Feature) -> Self {
		self.features = features;
		self
	}

	/// The table the parser reads from. [`Self::parse_entirely`] moves it to its [`ParserReturn`], after which only a
	/// [`Kind::Eof`] cursor is left here.
	#[inline]
	pub fn tokens(&self) -> &Tokens<'a> {
		&self.tokens
	}

	#[inline]
	pub fn alloc(&self) -> &'a Arena {
		self.alloc
	}

	/// Maximum nesting depth of substitution functions before parsing bails to `Unresolved`.
	pub const MAX_SUBSTITUTION_DEPTH: u8 = 32;

	/// Enters a substitution-function parse scope, incrementing the depth counter.
	///
	/// Returns `false` if the depth limit ([`Self::MAX_SUBSTITUTION_DEPTH`]) would be exceeded;
	/// callers should then consume the tokens as an unresolved token sequence instead of recursing.
	/// On success, callers MUST call [`Self::exit_substitution`] once parsing of the scope ends.
	#[inline]
	#[must_use]
	pub fn enter_substitution(&mut self) -> bool {
		if self.substitution_depth >= Self::MAX_SUBSTITUTION_DEPTH {
			return false;
		}
		self.substitution_depth += 1;
		true
	}

	/// Exits a substitution-function parse scope, decrementing the depth counter.
	#[inline]
	pub fn exit_substitution(&mut self) {
		debug_assert!(self.substitution_depth > 0);
		self.substitution_depth = self.substitution_depth.saturating_sub(1);
	}

	#[inline]
	pub fn enabled(&self, other: Feature) -> bool {
		self.features.contains(other)
	}

	/// The full source text the parser is reading from.
	#[inline]
	pub fn source_text(&self) -> &'a str {
		self.source_text
	}

	/// The source text from `offset` to the end.
	#[inline]
	pub fn source_from(&self, offset: SourceOffset) -> &'a str {
		&self.source_text[(offset.0 - self.base_offset) as usize..]
	}

	#[inline]
	pub fn is(&self, state: State) -> bool {
		self.state.contains(state)
	}

	#[inline]
	pub fn set_state(&mut self, state: State) -> State {
		let old = self.state;
		self.state = state;
		old
	}

	/// Clears `state`, keeping any other state, and returns the state before the change.
	#[inline]
	pub fn unset_state(&mut self, state: State) -> State {
		self.set_state(self.state & !state)
	}

	#[inline]
	pub fn set_skip(&mut self, skip: KindSet) -> KindSet {
		let old = self.skip;
		self.skip = skip;
		old
	}

	#[inline]
	pub fn set_stop(&mut self, stop: KindSet) -> KindSet {
		let old = self.stop;
		self.stop = stop;
		old
	}

	pub fn parse_entirely<T: Parse<'a> + ToCursors>(&mut self) -> ParserReturn<'a, T> {
		let output = match T::parse(self) {
			Ok(output) => Some(output),
			Err(error) => {
				self.errors.push(error);
				None
			}
		};
		let remaining_non_trivia = !self.at_end() && self.peek_n(1) != Kind::Eof;
		let at_end = self.peek_n_with_skip(1, KindSet::NONE) == Kind::Eof;

		if !at_end {
			let start = self.peek_n_with_skip(1, KindSet::NONE);
			let mut end;
			loop {
				end = self.next();
				if end == Kind::Eof {
					break;
				}
			}
			if remaining_non_trivia {
				self.errors.push(Diagnostic::new(start, Diagnostic::expected_end).with_end_cursor(end));
			}
		}
		let end = self.offset();
		let tokens = mem::replace(&mut self.tokens, Tokens::new(self.alloc, Span::new(end, end), iter::empty()));
		self.position = 0;
		let errors = mem::replace(&mut self.errors, Vec::new_in(self.alloc));
		let trivia = mem::replace(&mut self.trivia, Vec::new_in(self.alloc));
		ParserReturn::new(output, self.source_text, tokens, errors, trivia)
	}

	pub fn parse<T: Parse<'a>>(&mut self) -> Result<T> {
		T::parse(self)
	}

	pub fn parse_infallible<T: ParseInfallible<'a>>(&mut self) -> T {
		T::parse_infallible(self)
	}

	pub fn peek<T: Peek<'a>>(&self) -> bool {
		T::peek(self, self.peek_n(1))
	}

	pub fn parse_if_peek<T: Peek<'a> + Parse<'a>>(&mut self) -> Result<Option<T>> {
		if T::peek(self, self.peek_n(1)) { T::parse(self).map(Some) } else { Ok(None) }
	}

	pub fn try_parse<T: Parse<'a>>(&mut self) -> Result<T> {
		T::try_parse(self)
	}

	pub fn try_parse_if_peek<T: Peek<'a> + Parse<'a>>(&mut self) -> Result<Option<T>> {
		if T::peek(self, self.peek_n(1)) { T::try_parse(self).map(Some) } else { Ok(None) }
	}

	/// Records a diagnostic without ending the parse. Use this when a node recovers from an error and keeps the
	/// tokens it could not parse.
	#[inline]
	pub fn diagnose(&mut self, diagnostic: Diagnostic) {
		self.errors.push(diagnostic);
	}

	/// Returns the first diagnostic recorded after `checkpoint`, if any. A parse that recorded a diagnostic recovered
	/// from an error, so its result is not clean.
	#[inline]
	pub fn diagnostic_since(&self, checkpoint: &ParserCheckpoint) -> Option<Diagnostic> {
		self.errors.get(checkpoint.errors_pos as usize).copied()
	}

	/// Records that a token of `kind` is missing before the next token and returns a zero-length cursor which stands
	/// in for it. The cursor sits at the next token's offset so it keeps its place when cursors are written in
	/// source order.
	#[cold]
	pub fn missing(&mut self, kind: Kind) -> Cursor {
		let next = self.peek_n_with_skip(1, KindSet::NONE);
		let cursor = Cursor::new(next.offset(), Token::dummy(kind));
		self.diagnose(Diagnostic::new(next, Diagnostic::missing).with_desired_cursor(cursor));
		cursor
	}

	#[cold]
	pub(crate) fn missing_id(&mut self, kind: Kind) -> TokenId {
		let cursor = self.missing(kind);
		self.tokens.add_synthetic(cursor)
	}

	pub fn equals_atom(&self, c: Cursor, atom: &'static dyn DynAtomSet) -> bool {
		let mut cursor_bits = c.token().atom_bits();
		if cursor_bits == 0 {
			if c != KindSet::ATOM_LIKE {
				return false;
			}
			let source_cursor = self.to_source_cursor(c);
			cursor_bits = atom.str_to_bits(&source_cursor.parse(self.alloc));
		}
		cursor_bits == atom.bits()
	}

	pub fn to_atom<A: AtomSet + PartialEq>(&self, c: Cursor) -> A {
		let bits = c.token().atom_bits();
		if bits == 0 {
			if c != KindSet::ATOM_LIKE {
				return A::from_bits(0);
			}
			let source_cursor = self.to_source_cursor(c);
			return A::from_str(&source_cursor.parse(self.alloc));
		}
		#[cfg(debug_assertions)]
		if c == KindSet::ATOM_LIKE && c != Kind::Dimension {
			let is_dashed = c.token().is_dashed_ident();
			let source_cursor = self.to_source_cursor(c);
			let text = source_cursor.parse(self.alloc);
			let comparable = if is_dashed { &text[2..] } else { &text[..] };
			debug_assert!(
				A::from_bits(bits) == A::from_str(comparable),
				"{:?} -> {:?} != {:?} ({:?})",
				c,
				A::from_bits(bits),
				A::from_str(comparable),
				comparable
			);
		}
		A::from_bits(bits)
	}

	#[inline]
	fn current(&self) -> Cursor {
		self.tokens[self.position]
	}

	#[inline]
	pub fn offset(&self) -> SourceOffset {
		self.current().offset()
	}

	#[inline]
	pub fn at_end(&self) -> bool {
		self.current() == Kind::Eof
	}

	/// Restores a checkpoint. Discard nodes parsed after it before rewinding: their synthetic token IDs expire.
	pub fn rewind(&mut self, checkpoint: ParserCheckpoint) {
		let ParserCheckpoint { cursor: _, position, errors_pos, trivia_pos, added_len, skip, stop, state } = checkpoint;

		self.position = position as usize;

		self.errors.truncate(errors_pos as usize);
		self.trivia.truncate(trivia_pos as usize);
		self.tokens.truncate_added(added_len as usize);

		self.skip = skip;
		self.stop = stop;
		self.state = state;

		#[cfg(debug_assertions)]
		{
			self.last_cursor = None;
		}
	}

	#[inline]
	pub fn checkpoint(&self) -> ParserCheckpoint {
		ParserCheckpoint {
			cursor: self.current(),
			position: self.position as u32,
			errors_pos: self.errors.len() as u32,
			trivia_pos: self.trivia.len() as u32,
			added_len: self.tokens.added_len() as u32,
			skip: self.skip,
			stop: self.stop,
			state: self.state,
		}
	}

	#[inline]
	pub fn next_is_stop(&self) -> bool {
		self.peek_n(1) == self.stop
	}

	#[inline]
	pub(crate) fn peek_n_with_skip(&self, n: u8, skip: KindSet) -> Cursor {
		let mut remaining = n;
		let mut position = self.position;
		loop {
			let cursor = self.tokens[position];
			if cursor == Kind::Eof {
				return cursor;
			}
			if cursor != skip {
				remaining -= 1;
				if remaining == 0 {
					return cursor;
				}
			}
			position += 1;
		}
	}

	#[inline]
	pub fn peek_n(&self, n: u8) -> Cursor {
		self.peek_n_with_skip(n, self.skip)
	}

	#[inline]
	pub fn peek_n_including_whitespace(&self, n: u8) -> Cursor {
		self.peek_n_with_skip(n, self.skip.remove(Kind::Whitespace))
	}

	/// Returns the [Cursor] for a token that this parser has parsed.
	#[inline]
	pub fn cursor(&self, token: impl Into<TokenId>) -> Cursor {
		self.tokens.cursor(token.into())
	}

	pub fn to_source_cursor(&self, cursor: Cursor) -> SourceCursor<'a> {
		let start = (cursor.offset().0 - self.base_offset) as usize;
		SourceCursor::from(cursor, &self.source_text[start..start + cursor.len() as usize])
	}

	pub fn consume_trivia(&mut self) -> Vec<'a, Cursor> {
		let content = self.content_position();
		let mut trivia = Vec::new_in(self.alloc);
		for position in self.position..content {
			trivia.push(self.tokens[position]);
		}
		self.position = content;
		trivia
	}

	#[inline]
	fn content_position(&self) -> usize {
		let mut position = self.position;
		while self.tokens[position] != Kind::Eof && self.tokens[position] == self.skip {
			position += 1;
		}
		position
	}

	/// Advances past trivia without collecting it.
	pub fn skip_trivia(&mut self) {
		self.position = self.content_position();
	}

	fn advance_past_trivia(&mut self) -> Cursor {
		let start = self.position;
		self.position = self.content_position();
		if self.position != start {
			self.record_trivia(start);
		}
		self.current()
	}

	/// Consume trivia and attach it to the next content token for output preservation.
	/// This should be called when you want to consume whitespace/comments but preserve
	/// them for round-trip output fidelity.
	pub fn consume_trivia_as_leading(&mut self) {
		self.advance_past_trivia();
	}

	/// Records the tokens from `start` up to the current position as trivia.
	#[inline]
	fn record_trivia(&mut self, start: usize) {
		self.trivia.push(TriviaRun { start: start as u32, end: self.position as u32 });
	}

	/// Consume trivia, attaching it to the next content token only when it holds a comment.
	pub fn consume_trivia_keeping_comments(&mut self) {
		let start = self.position;
		self.position = self.content_position();
		if (start..self.position).any(|position| self.tokens[position] == Kind::Comment) {
			self.record_trivia(start);
		}
	}

	#[allow(clippy::should_implement_trait)]
	#[inline]
	pub fn next(&mut self) -> Cursor {
		self.advance().1
	}

	/// Consumes the next token as [`Self::next`] does, and also gives its [TokenId] in the parser's table.
	#[inline]
	pub fn advance(&mut self) -> (TokenId, Cursor) {
		let cursor = self.current();
		if cursor != Kind::Eof && cursor != self.skip {
			let id = TokenId::from_position(self.position);
			self.position += 1;
			self.track_last_cursor(cursor);
			return (id, cursor);
		}
		self.advance_with_trivia()
	}

	#[inline(always)]
	fn track_last_cursor(&mut self, _cursor: Cursor) {
		#[cfg(debug_assertions)]
		{
			if let Some(last_cursor) = self.last_cursor {
				debug_assert!(last_cursor != _cursor, "Detected a next loop, {_cursor:?} was fetched twice");
			}
			self.last_cursor = Some(_cursor);
		}
	}

	#[inline(never)]
	fn advance_with_trivia(&mut self) -> (TokenId, Cursor) {
		let cursor = self.advance_past_trivia();
		let id = TokenId::from_position(self.position);
		if cursor == Kind::Eof {
			#[cfg(debug_assertions)]
			{
				self.last_cursor = None;
			}
			return (id, cursor);
		}
		self.position += 1;
		self.track_last_cursor(cursor);
		(id, cursor)
	}
}

#[test]
fn next_passes_long_run_of_skip_tokens() {
	let str = "/*x*//*x*//*x*//*x*//*x*//*x*//*x*//*x*//*x*//*x*//*x*/a";
	let alloc = crate::Arena::default();
	let lexer = css_lexer::Lexer::new(&css_lexer::EmptyAtomSet::ATOMS, str);
	let mut p = Parser::new(&alloc, str, lexer);
	let c = p.next();
	assert_eq!(c.token(), Kind::Ident);
	assert!(p.at_end());
	assert_eq!(p.offset(), str.len() as u32);
}

#[test]
fn advance_gives_ids_which_resolve_to_their_cursors() {
	let alloc = crate::Arena::default();
	let source = Tokens::new(&alloc, Span::new(SourceOffset(0), SourceOffset(3)), cursors_from("a b", 0));
	let fragment = "c /**/d ";
	let mut parser = Parser::with_tokens(&alloc, source, fragment, SourceOffset(3), cursors_from(fragment, 3));
	for (text_offset, kind) in [(3, Kind::Ident), (9, Kind::Ident), (11, Kind::Eof)] {
		let (id, cursor) = parser.advance();
		assert_eq!((cursor.offset(), cursor.token().kind()), (SourceOffset(text_offset), kind));
		assert_eq!(parser.tokens.cursor(id), cursor);
	}
}

#[test]
fn rewind_keeps_trivia_past_u16() {
	let source = "/**/a".repeat(70_000);
	let alloc = crate::Arena::default();
	let lexer = css_lexer::Lexer::new(&css_lexer::EmptyAtomSet::ATOMS, &source);
	let mut parser = Parser::new(&alloc, &source, lexer);
	for _ in 0..69_000 {
		assert_eq!(parser.next().token(), Kind::Ident);
	}
	let trivia_len = parser.trivia.len();
	assert!(trivia_len > u16::MAX as usize);
	let checkpoint = parser.checkpoint();
	let speculative = parser.next();
	parser.rewind(checkpoint);
	assert_eq!(parser.trivia.len(), trivia_len);
	assert_eq!(parser.next(), speculative);
	assert_eq!(parser.trivia.len(), trivia_len + 1);
}

#[test]
fn with_tokens_records_trivia_at_its_place_in_the_whole_table() {
	let alloc = crate::Arena::default();
	let source = Tokens::new(&alloc, Span::new(SourceOffset(0), SourceOffset(3)), cursors_from("a b", 0));
	let fragment = "c /**/d ";
	let mut parser = Parser::with_tokens(&alloc, source, fragment, SourceOffset(3), cursors_from(fragment, 3));
	while parser.next() != Kind::Eof {}
	assert_eq!(&parser.trivia[..], [TriviaRun { start: 5, end: 7 }, TriviaRun { start: 8, end: 9 }]);
}

#[test]
fn peek_and_next() {
	let str = "0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21";
	let alloc = crate::Arena::default();
	let lexer = css_lexer::Lexer::new(&css_lexer::EmptyAtomSet::ATOMS, str);
	let mut p = Parser::new(&alloc, str, lexer);
	assert!(!p.at_end());
	assert_eq!(p.offset(), 0);
	for n in 0..=1 {
		let c = p.checkpoint();
		for i in 0..=19 {
			let c = p.peek_n(1);
			assert_eq!(c.token(), Kind::Number);
			assert_eq!(c.token().value(), i as f32);
			let c = p.peek_n(2);
			assert_eq!(c.token(), Kind::Number);
			assert_eq!(c.token().value(), (i + 1) as f32);
			let c = p.peek_n(3);
			assert_eq!(c.token(), Kind::Number);
			assert_eq!(c.token().value(), (i + 2) as f32);
			let c = p.next();
			assert_eq!(c.token().value(), i as f32);
			let c = p.peek_n(1);
			assert_eq!(c.token(), Kind::Number);
			assert_eq!(c.token().value(), (i + 1) as f32);
		}
		if n == 0 {
			p.rewind(c)
		}
	}
	let c = p.next();
	assert_eq!(c.token(), Kind::Number);
	assert_eq!(c.token().value(), 20.0);
	let c = p.next();
	assert_eq!(c.token(), Kind::Number);
	assert_eq!(c.token().value(), 21.0);
	let c = p.next();
	assert_eq!(c.token(), Kind::Eof);
}

#[test]
fn peek_and_next_with_whitsespace() {
	let str = "0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21";
	let alloc = crate::Arena::default();
	let lexer = css_lexer::Lexer::new(&css_lexer::EmptyAtomSet::ATOMS, str);
	let mut p = Parser::new(&alloc, str, lexer);
	p.set_skip(KindSet::COMMENTS);
	assert!(!p.at_end());
	assert_eq!(p.offset(), 0);
	for n in 0..=1 {
		let c = p.checkpoint();
		for i in 0..=19 {
			let c = p.peek_n(1);
			assert_eq!(c.token(), Kind::Number);
			assert_eq!(c.token().value(), i as f32);
			let c = p.peek_n(2);
			assert_eq!(c.token(), Kind::Whitespace);
			let c = p.peek_n(3);
			assert_eq!(c.token(), Kind::Number);
			assert_eq!(c.token().value(), (i + 1) as f32);
			let c = p.peek_n(4);
			assert_eq!(c.token(), Kind::Whitespace);
			let c = p.peek_n(5);
			assert_eq!(c.token(), Kind::Number);
			assert_eq!(c.token().value(), (i + 2) as f32);
			let c = p.next();
			assert_eq!(c.token().value(), i as f32);
			let c = p.peek_n(1);
			assert_eq!(c.token(), Kind::Whitespace);
			let c = p.peek_n(2);
			assert_eq!(c.token(), Kind::Number);
			assert_eq!(c.token().value(), (i + 1) as f32);
			p.next();
		}
		if n == 0 {
			p.rewind(c);
		}
	}
	let c = p.next();
	assert_eq!(c.token(), Kind::Number);
	assert_eq!(c.token().value(), 20.0);
	let c = p.next();
	assert_eq!(c.token(), Kind::Whitespace);
	let c = p.next();
	assert_eq!(c.token(), Kind::Number);
	assert_eq!(c.token().value(), 21.0);
	let c = p.next();
	assert_eq!(c.token(), Kind::Eof);
}

#[cfg(test)]
fn cursors_from(source: &str, base_offset: u32) -> impl Iterator<Item = Cursor> {
	css_lexer::Lexer::new(&css_lexer::EmptyAtomSet::ATOMS, source)
		.map(move |cursor| Cursor::new(SourceOffset(base_offset + cursor.offset().0), cursor.token()))
}

#[test]
fn with_tokens_offsets_cursors_from_base() {
	let str = "a b";
	let alloc = crate::Arena::default();
	let mut p = Parser::with_tokens(&alloc, Tokens::empty(&alloc), str, SourceOffset(100), cursors_from(str, 100));
	assert_eq!(p.offset(), 100);
	assert_eq!(p.source_from(SourceOffset(101)), " b");
	let first = p.next();
	assert_eq!(first.offset(), 100);
	assert_eq!(p.to_source_cursor(first).source(), "a");
	let second = p.next();
	assert_eq!(second.offset(), 102);
	assert_eq!(p.to_source_cursor(second).source(), "b");
	assert_eq!(p.source_from(second.end_offset()), "");
	let eof = p.next();
	assert_eq!(eof.token(), Kind::Eof);
	assert_eq!(eof.offset(), 103);
}

#[test]
fn with_tokens_eof_follows_last_token() {
	let str = "0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21";
	let end = 1000 + str.len() as u32;
	let alloc = crate::Arena::default();
	let mut p = Parser::with_tokens(&alloc, Tokens::empty(&alloc), str, SourceOffset(1000), cursors_from(str, 1000));
	let peeked = p.peek_n(23);
	assert_eq!(peeked.token(), Kind::Eof);
	assert_eq!(peeked.offset(), end);
	for i in 0..=21 {
		let number = p.next();
		assert_eq!(p.to_source_cursor(number).source(), i.to_string());
	}
	let eof = p.next();
	assert_eq!(eof.token(), Kind::Eof);
	assert_eq!(eof.offset(), end);
}

#[test]
fn empty_source_stays_at_eof() {
	let alloc = crate::Arena::default();
	let mut parser = Parser::with_tokens(&alloc, Tokens::empty(&alloc), "", SourceOffset(100), cursors_from("", 100));
	assert!(parser.at_end());
	for _ in 0..2 {
		for cursor in [parser.peek_n(1), parser.peek_n(5), parser.next()] {
			assert_eq!(cursor.token(), Kind::Eof);
			assert_eq!(cursor.offset(), 100);
		}
	}
}

#[test]
fn starts_where_an_advanced_lexer_stopped() {
	let source = "a b";
	let alloc = crate::Arena::default();
	let mut lexer = css_lexer::Lexer::new(&css_lexer::EmptyAtomSet::ATOMS, source);
	lexer.next();
	let mut parser = Parser::new(&alloc, source, lexer);
	assert_eq!(parser.offset(), 1);
	assert_eq!(parser.next().offset(), 2);
	let eof = parser.next();
	assert_eq!(eof.token(), Kind::Eof);
	assert_eq!(eof.offset(), 3);
}

#[test]
fn parse_entirely_returns_every_token() {
	let source = " a /**/ b ";
	let alloc = crate::Arena::default();
	let expected: std::vec::Vec<Cursor> = cursors_from(source, 100).collect();
	let mut parser =
		Parser::with_tokens(&alloc, Tokens::empty(&alloc), source, SourceOffset(100), cursors_from(source, 100));
	let result = parser.parse_entirely::<crate::ComponentValues>();
	for (position, cursor) in expected.iter().enumerate() {
		assert_eq!(result.tokens[position], *cursor);
	}
	let eof = result.tokens[expected.len()];
	assert_eq!(eof.token(), Kind::Eof);
	assert_eq!(eof.offset(), 110);
	assert!(parser.at_end());
	assert_eq!(parser.offset(), 110);
}

#[test]
fn with_tokens_reads_only_its_own_fragment() {
	let alloc = crate::Arena::default();
	let source = "a b";
	let tokens = Parser::new(&alloc, source, cursors_from(source, 0)).parse_entirely::<crate::ComponentValues>().tokens;
	let mut expected: std::vec::Vec<Cursor> = cursors_from(source, 0).collect();
	expected.push(Cursor::new(SourceOffset(3), Token::EOF));

	let mut first = Parser::with_tokens(&alloc, tokens, "c d", SourceOffset(3), cursors_from("c d", 3));
	let tokens = first.parse_entirely::<crate::ComponentValues>().tokens;
	expected.extend(cursors_from("c d", 3));
	expected.push(Cursor::new(SourceOffset(6), Token::EOF));

	let mut second = Parser::with_tokens(&alloc, tokens, "e", SourceOffset(6), cursors_from("e", 6));
	let peeked = second.peek_n(2);
	assert_eq!((peeked.token().kind(), peeked.offset().0), (Kind::Eof, 7));
	let ident = second.next();
	assert_eq!(second.to_source_cursor(ident).source(), "e");
	for _ in 0..2 {
		let eof = second.next();
		assert_eq!((eof.token().kind(), eof.offset().0), (Kind::Eof, 7));
	}
	let tokens = second.parse_entirely::<crate::ComponentValues>().tokens;
	expected.push(ident);
	expected.push(Cursor::new(SourceOffset(7), Token::EOF));

	assert_eq!(tokens.added_len(), 6);
	for (position, cursor) in expected.iter().enumerate() {
		assert_eq!(tokens[position], *cursor, "position {position}");
	}
}

#[test]
fn truncate_added_undoes_only_the_last_fragment() {
	let alloc = crate::Arena::default();
	let source = Tokens::new(&alloc, Span::new(SourceOffset(0), SourceOffset(1)), cursors_from("a", 0));
	let kept = Parser::with_tokens(&alloc, source, "b", SourceOffset(1), cursors_from("b", 1))
		.parse_entirely::<crate::T![Ident]>()
		.tokens;
	let kept_len = kept.added_len();

	let rejected = Parser::with_tokens(&alloc, kept, "c d", SourceOffset(2), cursors_from("c d", 2))
		.parse_entirely::<crate::T![Ident]>();
	assert!(!rejected.errors.is_empty());
	let mut tokens = rejected.tokens;
	assert!(tokens.added_len() > kept_len);
	tokens.truncate_added(kept_len);
	assert_eq!(tokens.added_len(), kept_len);

	let tokens = Parser::with_tokens(&alloc, tokens, "e", SourceOffset(2), cursors_from("e", 2))
		.parse_entirely::<crate::T![Ident]>()
		.tokens;
	let offsets: std::vec::Vec<u32> = (0..6).map(|position| tokens[position].offset().0).collect();
	assert_eq!(offsets, [0, 1, 1, 2, 2, 3]);
}

#[test]
fn test_missing_close_is_discarded_when_rewinding_a_fragment() {
	let alloc = Arena::new();
	let source = Tokens::new(&alloc, Span::new(SourceOffset(0), SourceOffset(1)), cursors_from("a", 0));
	let mut parser = Parser::with_tokens(&alloc, source, "f(a", SourceOffset(1), cursors_from("f(a", 1));
	let checkpoint = parser.checkpoint();
	let initial_len = parser.tokens().added_len();

	let block = parser.parse::<crate::FunctionBlock>().unwrap();
	let close = parser.cursor(block.close);
	assert_eq!(close.offset(), SourceOffset(4));
	assert!(close.token().is_synthetic());
	let spaced = block.close.with_associated_whitespace(crate::AssociatedWhitespaceRules::EnforceBefore);
	let spaced = parser.cursor(spaced.with_associated_whitespace(crate::AssociatedWhitespaceRules::none()));
	assert_eq!(spaced, close);
	assert_eq!(parser.next().token().kind(), Kind::Eof);
	assert_eq!(parser.tokens().added_len(), initial_len + 1);

	parser.rewind(checkpoint);
	assert_eq!(parser.tokens().added_len(), initial_len);
	let result = parser.parse_entirely::<crate::FunctionBlock>();
	assert_eq!(result.errors.len(), 1);
	assert_eq!(result.tokens.added_len(), initial_len + 1);
	assert_eq!(result.tokens.cursor(result.output.unwrap().close.into()), close);
}

#[test]
fn peek_n_matches_token_sequence() {
	let str = "a /**/ 1 /**//**//**//**//**//**//**//**//**//**//**//**//**/ b  , /**/ c 2 3 4 5 6 7 8 9 10 11 12 13 d";
	let tokens: std::vec::Vec<Cursor> = css_lexer::Lexer::new(&css_lexer::EmptyAtomSet::ATOMS, str).collect();
	for skip in [KindSet::NONE, KindSet::COMMENTS, KindSet::WHITESPACE, KindSet::TRIVIA] {
		let alloc = crate::Arena::default();
		let lexer = css_lexer::Lexer::new(&css_lexer::EmptyAtomSet::ATOMS, str);
		let mut p = Parser::new(&alloc, str, lexer);
		p.set_skip(skip);
		let expected: std::vec::Vec<Cursor> = tokens.iter().copied().filter(|cursor| *cursor != skip).collect();
		for position in 0..expected.len() {
			for n in 1..=16u8 {
				let got = p.peek_n(n);
				match expected.get(position + n as usize - 1) {
					Some(want) => assert_eq!(
						(got.offset(), got.token()),
						(want.offset(), want.token()),
						"skip {skip:?} position {position} n {n}"
					),
					None => assert_eq!(
						(got.offset().0 as usize, got.token().kind()),
						(str.len(), Kind::Eof),
						"skip {skip:?} position {position} n {n}"
					),
				}
			}
			p.next();
		}
	}
}

#[test]
fn advance_matches_advance_with_trivia() {
	let str =
		"a /**/ 1 /**//**//**//**//**//**//**//**//**//**//**//**//**/ b  , /**/ c 2 3 4 5 6 7 8 9 10 11 12 13 d 'x";
	for skip in [KindSet::NONE, KindSet::COMMENTS, KindSet::WHITESPACE, KindSet::TRIVIA] {
		let alloc = crate::Arena::default();
		let mut fast = Parser::new(&alloc, str, css_lexer::Lexer::new(&css_lexer::EmptyAtomSet::ATOMS, str));
		let mut slow = Parser::new(&alloc, str, css_lexer::Lexer::new(&css_lexer::EmptyAtomSet::ATOMS, str));
		fast.set_skip(skip);
		slow.set_skip(skip);
		for step in 0..64 {
			let (got_id, got) = fast.advance();
			let (want_id, want) = slow.advance_with_trivia();
			assert_eq!(got_id, want_id, "skip {skip:?} step {step}");
			assert_eq!((got.offset(), got.token()), (want.offset(), want.token()), "skip {skip:?} step {step}");
			assert_eq!(fast.position, slow.position, "skip {skip:?} step {step}");
			assert_eq!(fast.trivia, slow.trivia, "skip {skip:?} step {step}");
		}
	}
}
