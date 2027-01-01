use crate::{Cursor, CursorSink, Parse, Parser, Peek, SemanticEq, ToCursors, Tokens};
use css_lexer::KindSet;
use csskit_arena::Box;
use std::alloc::Allocator;

impl<'a, T: ToCursors, A: Allocator> ToCursors for Box<'a, T, A> {
	fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
		(**self).to_cursors(s);
	}

	#[inline]
	fn has_cursors(&self) -> bool {
		(**self).has_cursors()
	}
}

impl<'a, T: SemanticEq, A: Allocator> SemanticEq for Box<'a, T, A> {
	fn semantic_eq(&self, other: &Self, tokens: &Tokens, source_text: &str) -> bool {
		(**self).semantic_eq(other, tokens, source_text)
	}
}

impl<'a, M: crate::NodeMetadata, T: crate::NodeWithMetadata<M>, A: Allocator> crate::NodeWithMetadata<M>
	for Box<'a, T, A>
{
	fn self_metadata(&self) -> M {
		(**self).self_metadata()
	}

	fn metadata(&self) -> M {
		(**self).metadata()
	}

	#[inline]
	fn merge_metadata(&self, meta: &mut M) {
		(**self).merge_metadata(meta)
	}
}

impl<'a, T: Peek<'a>, A: Allocator> Peek<'a> for Box<'a, T, A> {
	const PEEK_KINDSET: KindSet = T::PEEK_KINDSET;

	#[inline]
	fn peek(p: &Parser<'a>, c: Cursor) -> bool {
		T::peek(p, c)
	}
}

impl<'a, T: Parse<'a>> Parse<'a> for Box<'a, T> {
	fn parse(p: &mut Parser<'a>) -> crate::Result<Self> {
		let value = T::parse(p)?;
		Ok(Box::new_in(p.alloc(), value))
	}
}

#[cfg(test)]
mod test {
	use crate::{Arena, ComponentValues, EmptyAtomSet, Parser};
	use css_lexer::Lexer;
	use std::panic::{AssertUnwindSafe, catch_unwind};

	#[test]
	fn parsing_beyond_default_arena_capacity_does_not_panic() {
		let source = "a ".repeat(16_384);
		let result = catch_unwind(AssertUnwindSafe(|| {
			let arena = Arena::new();
			let lexer = Lexer::new(&EmptyAtomSet::ATOMS, &source);
			let mut parser = Parser::new(&arena, &source, lexer);
			let _ = parser.parse_entirely::<ComponentValues>();
		}));

		assert!(result.is_ok(), "arena exhaustion must not abort parsing");
	}
}
