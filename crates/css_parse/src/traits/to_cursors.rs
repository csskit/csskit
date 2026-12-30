use super::prelude::*;
use crate::{CursorSink, SourceOffset, Span};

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

	/// The [Span] of source text which this node covers, from its earliest cursor to its latest.
	///
	/// Absent nodes (such as [None], or an empty list) have a span of [Span::DUMMY], which leaves any span it is added to
	/// unchanged. This reads every cursor of the node, so avoid calling it on each level of a deep tree.
	fn to_span(&self) -> Span {
		let mut sink = SpanSink(Span::DUMMY);
		self.to_cursors(&mut sink);
		sink.0
	}
}

struct SpanSink(Span);

impl CursorSink for SpanSink {
	#[inline]
	fn append(&mut self, cursor: Cursor) {
		self.0 = self.0 + cursor.span();
	}

	fn empty_at(&mut self, offset: SourceOffset) {
		self.0 = self.0 + Span::new(offset, offset);
	}
}

impl ToCursors for Cursor {
	fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
		s.append(*self);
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
}

macro_rules! impl_tuple {
    ($($T:ident),*) => {
        impl<$($T),*> ToCursors for ($($T),*)
        where
            $($T: ToCursors,)*
        {
            #[allow(non_snake_case)]
            #[allow(unused)]
            fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
                let ($($T),*) = self;
                $($T.to_cursors(s);)*
            }
        }
    };
}

impl_tuple!(A, B);
impl_tuple!(A, B, C);
impl_tuple!(A, B, C, D);
impl_tuple!(A, B, C, D, E);
impl_tuple!(A, B, C, D, E, F);
impl_tuple!(A, B, C, D, E, F, G);
impl_tuple!(A, B, C, D, E, F, G, H);
impl_tuple!(A, B, C, D, E, F, G, H, I);
impl_tuple!(A, B, C, D, E, F, G, H, I, J);
impl_tuple!(A, B, C, D, E, F, G, H, I, J, K);
impl_tuple!(A, B, C, D, E, F, G, H, I, J, K, L);
