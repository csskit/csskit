use super::prelude::*;
use crate::{CursorSink, SourceOffset, Span, TokenId, Tokens};

/// This trait allows AST nodes to decompose themselves back into a set of (ordered) [Cursors][crate::Cursor].
///
/// This trait is useful to implement because downstream operations can use it to reconstruct source text from Nodes,
/// including after mutating Nodes, such as transforming them (e.g. minification or formatting).
///
/// Nodes that implement this trait should call `s.append()` in the order that those [Cursors][crate::Cursor] were parsed,
/// unless there's a good reason not to. Some good reasons not to:
///
///  - The specification supplies a specific grammar order.
///  - Doing so would require creating many intermediary enums or structs.
///
pub trait ToCursors {
	fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized));

	/// The [Span] of source text which this node covers, from its earliest cursor to its latest. `tokens` must be the
	/// table which this node was parsed with.
	///
	/// Absent nodes (such as [None], or an empty list) have a span of [Span::DUMMY], which leaves any span it is added to
	/// unchanged. Delimited blocks bound their span from their outer delimiters rather than walking their contents.
	fn to_span(&self, tokens: &Tokens) -> Span {
		let mut sink = SpanSink { tokens, span: Span::DUMMY };
		self.to_cursors(&mut sink as &mut dyn CursorSink);
		sink.span
	}

	/// Returns `true` if this node emits at least one cursor.
	fn has_cursors(&self) -> bool {
		let mut sink = HasCursorsSink(false);
		self.to_cursors(&mut sink as &mut dyn CursorSink);
		sink.0
	}
}

struct SpanSink<'t> {
	tokens: &'t Tokens<'t>,
	span: Span,
}

impl CursorSink for SpanSink<'_> {
	#[inline]
	fn append(&mut self, cursor: Cursor) {
		self.span = self.span + cursor.span();
	}

	#[inline]
	fn cursor(&self, id: TokenId) -> Cursor {
		self.tokens.cursor(id)
	}

	fn empty_at(&mut self, offset: SourceOffset) {
		self.span = self.span + Span::new(offset, offset);
	}

	#[inline]
	fn skip_bounded(&self) -> bool {
		true
	}
}

struct HasCursorsSink(bool);

impl CursorSink for HasCursorsSink {
	#[inline]
	fn append(&mut self, _: Cursor) {
		self.0 = true;
	}

	#[inline]
	fn cursor(&self, _: TokenId) -> Cursor {
		Cursor::dummy(css_lexer::Token::EOF)
	}

	#[inline]
	fn skip_bounded(&self) -> bool {
		true
	}
}

impl ToCursors for Cursor {
	fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
		s.append(*self);
	}

	#[inline]
	fn has_cursors(&self) -> bool {
		true
	}
}

impl<T> ToCursors for Option<T>
where
	T: ToCursors,
{
	fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
		if let Some(t) = self {
			ToCursors::to_cursors(t, s);
		}
	}

	#[inline]
	fn has_cursors(&self) -> bool {
		self.as_ref().is_some_and(ToCursors::has_cursors)
	}
}

impl<'a, T, A: Allocator> ToCursors for Vec<'a, T, A>
where
	T: ToCursors,
{
	fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
		for item in self.iter() {
			ToCursors::to_cursors(item, s);
		}
	}

	#[inline]
	fn has_cursors(&self) -> bool {
		self.iter().any(ToCursors::has_cursors)
	}
}

macro_rules! impl_tuple {
	($($T:ident: $i:tt),+) => {
		impl<$($T),+> ToCursors for ($($T),+)
		where
			$($T: ToCursors,)+
		{
			fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
				$(self.$i.to_cursors(s);)+
			}

			#[inline]
			fn has_cursors(&self) -> bool {
				$(self.$i.has_cursors())||+
			}
		}
	};
}

impl_tuple!(A: 0, B: 1);
impl_tuple!(A: 0, B: 1, C: 2);
impl_tuple!(A: 0, B: 1, C: 2, D: 3);
impl_tuple!(A: 0, B: 1, C: 2, D: 3, E: 4);
impl_tuple!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5);
impl_tuple!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6);
impl_tuple!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7);
impl_tuple!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7, I: 8);
impl_tuple!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7, I: 8, J: 9);
impl_tuple!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7, I: 8, J: 9, K: 10);
impl_tuple!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7, I: 8, J: 9, K: 10, L: 11);

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{
		Arena, Block, BlockContents, DeclarationList, DeclarationValue, EmptyAtomSet, FunctionBlock, NodeMetadata,
		NodeWithMetadata, Parse, Parser, Result, RuleList, RuleVariants, SemanticEq, SimpleBlock, T,
	};
	use css_lexer::Lexer;

	struct CountingSpanSink<'t> {
		tokens: &'t Tokens<'t>,
		bounded: bool,
		span: Span,
		cursors: usize,
	}

	impl CursorSink for CountingSpanSink<'_> {
		fn append(&mut self, cursor: Cursor) {
			self.span = self.span + cursor.span();
			self.cursors += 1;
		}

		fn cursor(&self, id: TokenId) -> Cursor {
			self.tokens.cursor(id)
		}

		fn empty_at(&mut self, offset: SourceOffset) {
			self.span = self.span + Span::new(offset, offset);
		}

		fn skip_bounded(&self) -> bool {
			self.bounded
		}
	}

	#[derive(Debug)]
	struct TestDecl(T![Ident]);

	impl<'a, M: NodeMetadata> DeclarationValue<'a, M> for TestDecl {
		fn parse_specified_declaration_value(p: &mut Parser<'a>, _: Cursor) -> Result<Self> {
			p.parse::<T![Ident]>().map(Self)
		}
	}

	impl ToCursors for TestDecl {
		fn to_cursors(&self, sink: &mut (impl CursorSink + ?Sized)) {
			ToCursors::to_cursors(&self.0, sink);
		}
	}

	impl SemanticEq for TestDecl {
		fn semantic_eq(&self, other: &Self, tokens: &Tokens, source_text: &str) -> bool {
			self.0.semantic_eq(&other.0, tokens, source_text)
		}
	}

	impl<M: NodeMetadata> NodeWithMetadata<M> for TestDecl {
		fn metadata(&self) -> M {
			M::default()
		}
	}

	#[derive(Debug)]
	struct TestRule<'a>(T![Ident], Block<'a, TestDecl, TestRule<'a>, ()>);

	impl<'a> Parse<'a> for TestRule<'a> {
		fn parse(p: &mut Parser<'a>) -> Result<Self> {
			Ok(Self(p.parse::<T![Ident]>()?, p.parse()?))
		}
	}

	impl<'a> ToCursors for TestRule<'a> {
		fn to_cursors(&self, sink: &mut (impl CursorSink + ?Sized)) {
			ToCursors::to_cursors(&self.0, sink);
			ToCursors::to_cursors(&self.1, sink);
		}
	}

	impl<'a> NodeWithMetadata<()> for TestRule<'a> {
		fn metadata(&self) {}
	}

	impl<'a> RuleVariants<'a> for TestRule<'a> {
		type DeclarationValue = TestDecl;
		type Metadata = ();
	}

	fn assert_bounded_span_matches_full<'a, N: Parse<'a> + ToCursors>(
		alloc: &'a Arena,
		source: &'a str,
		expected_bounded_cursors: usize,
	) {
		let lexer = Lexer::new(&EmptyAtomSet::ATOMS, source);
		let mut parser = Parser::new(alloc, source, lexer);
		let node = parser.parse::<N>().unwrap();
		let tokens = parser.tokens();
		let [full, bounded] = [false, true].map(|bounded| {
			let mut sink = CountingSpanSink { tokens, bounded, span: Span::DUMMY, cursors: 0 };
			node.to_cursors(&mut sink);
			sink
		});
		assert_eq!(node.to_span(tokens), full.span, "{source:?}");
		assert_eq!(bounded.span, full.span, "{source:?}");
		assert_eq!(bounded.cursors, expected_bounded_cursors, "{source:?}");
	}

	#[test]
	fn skip_bounded_matches_full_span_for_all_delimited_blocks() {
		let alloc = Arena::new();
		for source in ["{}", "{color:black;width:auto}", "{color:black", "{color:black /* c */   "] {
			assert_bounded_span_matches_full::<Block<'_, TestDecl, TestRule<'_>, ()>>(&alloc, source, 2);
			assert_bounded_span_matches_full::<DeclarationList<'_, TestDecl, ()>>(&alloc, source, 2);
		}
		for source in ["{}", "{a{color:black}}", "{a{color:black}   ", "{a{color:black /* c */"] {
			assert_bounded_span_matches_full::<RuleList<'_, TestRule<'_>, ()>>(&alloc, source, 2);
		}
		for source in ["[]", "[one two]", "[one two   ", "(one(two) /* c */"] {
			assert_bounded_span_matches_full::<SimpleBlock<'_>>(&alloc, source, 2);
		}
		for source in ["foo()", "foo(bar baz)", "foo(bar   ", "foo(bar /* c */"] {
			assert_bounded_span_matches_full::<FunctionBlock<'_>>(&alloc, source, 2);
		}
		assert_bounded_span_matches_full::<BlockContents<'_, TestDecl, TestRule<'_>, ()>>(
			&alloc,
			"color:black; a { width: auto; height: auto; } margin: zero",
			10,
		);
	}
}
