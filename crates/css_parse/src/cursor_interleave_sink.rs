use crate::{Cursor, CursorSink, Kind, SourceOffset};

/// This is a [CursorSink] that wraps a Sink (`impl CursorSink`) and a slice of [Cursor]s to interleave. On each
/// [CursorSink::append()] call, will append to the delegate sink, while also interleaving any of the Cursors from the
/// slice of [Cursor]s, in the right places.
///
/// This is useful as way to interleave ancilliary cursors, for example trivia. Cursors at or past `end`, such as those
/// of nodes parsed into a tree after the source, pass through without interleaving.
pub struct CursorInterleaveSink<'a, S: ?Sized> {
	sink: &'a mut S,
	interleave: &'a [Cursor],
	runs: &'a [(u32, Cursor)],
	end: SourceOffset,
	pub(crate) passed: usize,
	#[cfg(debug_assertions)]
	seen_eof: bool,
}

impl<'a, S: CursorSink + ?Sized> CursorInterleaveSink<'a, S> {
	pub fn new(sink: &'a mut S, interleave: &'a [Cursor], runs: &'a [(u32, Cursor)], end: SourceOffset) -> Self {
		Self {
			sink,
			interleave,
			runs,
			end,
			passed: 0,
			#[cfg(debug_assertions)]
			seen_eof: false,
		}
	}

	fn run_end(&self, index: usize) -> usize {
		index.checked_sub(1).map_or(0, |i| self.runs[i].0 as usize)
	}
}

impl<'a, S: CursorSink + ?Sized> CursorSink for CursorInterleaveSink<'a, S> {
	fn append(&mut self, c: Cursor) {
		#[cfg(debug_assertions)]
		{
			debug_assert!(!self.seen_eof, "Received cursor after EOF: {:?}", c);
			if c == Kind::Eof {
				self.seen_eof = true;
			}
		}

		if c != Kind::Eof && c.offset() >= self.end {
			self.sink.append(c);
			return;
		}
		if c == Kind::Eof {
			for trivia in &self.interleave[self.run_end(self.passed)..] {
				self.sink.append_trivia(*trivia);
			}
			self.passed = self.runs.len();
		} else {
			let before = |(_, anchor): &(u32, Cursor)| anchor.offset() < c.offset();
			let passed = self.passed;
			let start = if passed > 0 && !before(&self.runs[passed - 1]) {
				self.runs[..passed].partition_point(before)
			} else {
				passed + self.runs[passed..].iter().take_while(|run| before(run)).count()
			};
			let matched = self.runs[start..]
				.iter()
				.take_while(|(_, anchor)| anchor.offset() == c.offset())
				.position(|(_, anchor)| anchor.kind() == c.kind() || (!anchor.is_empty() && !c.is_empty()));
			if let Some(index) = matched {
				let index = start + index;
				for trivia in &self.interleave[self.run_end(index)..self.run_end(index + 1)] {
					self.sink.append_trivia(*trivia);
				}
				self.passed = passed.max(index + 1);
			} else {
				self.passed = passed.max(start);
			}
		}

		self.sink.append(c);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{Arena, KindSet, Parser, Vec};
	use css_lexer::{EmptyAtomSet, Lexer, Token};

	fn lex(source: &str) -> std::vec::Vec<Cursor> {
		Lexer::new(&EmptyAtomSet::ATOMS, source).collect()
	}

	fn interleaved_offsets(
		interleave: &[Cursor],
		runs: &[(u32, Cursor)],
		cursors: &[Cursor],
		end: SourceOffset,
	) -> std::vec::Vec<u32> {
		let alloc = Arena::default();
		let mut written = Vec::new_in(&alloc);
		let mut sink = CursorInterleaveSink::new(&mut written, interleave, runs, end);
		for cursor in cursors {
			sink.append(*cursor);
		}
		written.iter().map(|cursor| cursor.offset().0).collect()
	}

	#[test]
	fn passes_through_cursors_past_end() {
		let tokens = lex("a b ");
		let end = SourceOffset(4);
		let inserted = Cursor::new(end, Token::COMMA);
		let eof = Cursor::new(end, Token::EOF);
		let offsets = interleaved_offsets(
			&[tokens[1], tokens[3]],
			&[(1, tokens[2]), (2, eof)],
			&[tokens[0], inserted, tokens[2], eof],
			end,
		);
		assert_eq!(offsets, [0, 4, 1, 2, 3, 4]);
	}

	#[test]
	fn writes_trivia_after_inserted_token_and_before_real_token() {
		let tokens = lex("a /**/ b");
		let end = SourceOffset(8);
		let real = tokens[4];
		let inserted = Cursor::new(real.offset(), Token::dummy(Kind::RightParen));
		let eof = Cursor::new(end, Token::EOF);
		let offsets = interleaved_offsets(&tokens[1..4], &[(3, real)], &[tokens[0], inserted, real, eof], end);
		assert_eq!(offsets, [0, 7, 1, 2, 6, 7, 8]);
	}

	#[test]
	fn writes_trivia_with_its_token_when_cursors_are_out_of_order() {
		let tokens = lex("a b c d");
		let end = SourceOffset(7);
		let eof = Cursor::new(end, Token::EOF);
		let cursors = [tokens[0], tokens[6], tokens[2], tokens[4], eof];
		let offsets = interleaved_offsets(
			&[tokens[1], tokens[3], tokens[5]],
			&[(1, tokens[2]), (2, tokens[4]), (3, tokens[6])],
			&cursors,
			end,
		);
		assert_eq!(offsets, [0, 5, 6, 1, 2, 3, 4, 7]);
	}

	#[test]
	fn writes_trivia_across_a_gap_before_a_same_kind_insertion() {
		let source = "a x)";
		let tokens = lex(source);
		let alloc = Arena::default();
		let inserted = Cursor::new(tokens[3].offset(), Token::dummy(Kind::RightParen));
		let mut parser = Parser::new(&alloc, source, [tokens[0], tokens[1], inserted].into_iter());
		let first = parser.next();
		let anchor = parser.next();
		let end = SourceOffset(4);
		let offsets = interleaved_offsets(
			&parser.trivia,
			&parser.trivia_runs,
			&[first, anchor, Cursor::new(end, Token::EOF)],
			end,
		);
		assert_eq!(offsets, [0, 1, 3, 4]);
	}

	#[test]
	fn keeps_separately_skipped_runs_apart() {
		for (source, expected) in [(" ;b", [1, 2, 3]), (" ;", [0, 1, 2])] {
			let alloc = Arena::default();
			let mut parser = Parser::new(&alloc, source, Lexer::new(&EmptyAtomSet::ATOMS, source));
			parser.consume_trivia_as_leading();
			parser.set_skip(KindSet::TRIVIA.add(Kind::Semicolon));
			parser.consume_trivia_as_leading();
			let end = SourceOffset(source.len() as u32);
			let mut cursors = std::vec::Vec::new();
			while !parser.at_end() {
				cursors.push(parser.next());
			}
			cursors.push(Cursor::new(end, Token::EOF));
			assert_eq!(interleaved_offsets(&parser.trivia, &parser.trivia_runs, &cursors, end), expected, "{source:?}");
		}
	}
}
