use super::prelude::*;
use crate::{Arena, IntoIter, Result, token_macros::Comma};
use std::{
	ops::{Index, IndexMut},
	slice::{Iter, IterMut},
};

/// This is a generic type that can be used for AST nodes representing multiple multiple items separated with commas.
///
/// This can be used for any grammar which defines a Comma Separated group (`[]#`).
///
/// The given `<T>` will be parsed first, followed by a comma. Parsing completes if the comma isn't found.
///
/// As `<T>` is parsed first, it can have any number of interior commas, however if T should ideally not consume
/// trailing commas, as doing so would likely mean only a single T in this struct.
///
/// The effective grammar for this struct is:
///
/// ```md
/// <comma-separated>
///  │├─╭─ <T> ─╮─ "," ─╭─┤│
///     │       ╰───────╯
///     ╰───────╯
/// ```
///
/// [1]: https://drafts.csswg.org/css-syntax-3/#typedef-at-rule-list
#[node]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde(transparent))]
pub struct CommaSeparated<'a, T, const MIN: usize = 1> {
	items: Vec<'a, (T, Option<Comma>)>,
}

impl<'a, T, const MIN: usize> CommaSeparated<'a, T, MIN> {
	pub fn new_in(alloc: &'a Arena) -> Self {
		Self { items: Vec::new_in(alloc) }
	}

	pub fn is_empty(&self) -> bool {
		self.items.is_empty()
	}

	pub fn len(&self) -> usize {
		self.items.len()
	}

	/// Moves all items from `other` to the end of this list, using `comma` between non-empty lists.
	pub fn append(&mut self, comma: Comma, other: &mut Self) {
		if other.is_empty() {
			return;
		}
		if let Some((_, separator)) = self.items.last_mut() {
			*separator = Some(comma);
		}
		self.items.append(&mut other.items);
	}

	/// Retains only the items for which `f` returns `true`, keeping at least `MIN` items. `f` is called on every item
	/// in order, with whether that item may still be removed; once only `MIN` remain, the rest are kept whatever `f`
	/// returns. The last remaining item has no trailing comma.
	pub fn retain_mut<F: FnMut(&mut T, bool) -> bool>(&mut self, mut f: F) {
		let mut len = self.items.len();
		self.items.retain_mut(|(item, _)| {
			if f(item, len > MIN) || len <= MIN {
				return true;
			}
			len -= 1;
			false
		});
		if let Some((_, comma)) = self.items.last_mut() {
			*comma = None;
		}
	}
}

impl<'a, T: Peek<'a>, const MIN: usize> Peek<'a> for CommaSeparated<'a, T, MIN> {
	const PEEK_KINDSET: KindSet = T::PEEK_KINDSET;

	#[inline]
	fn peek(p: &Parser<'a>, c: Cursor) -> bool {
		T::peek(p, c)
	}
}

impl<'a, T: Parse<'a> + Peek<'a>, const MIN: usize> Parse<'a> for CommaSeparated<'a, T, MIN> {
	fn parse(p: &mut Parser<'a>) -> Result<Self> {
		let mut items = Self::new_in(p.alloc());
		if MIN == 0 && !<T>::peek(p, p.peek_n(1)) {
			return Ok(items);
		}
		loop {
			let item = p.parse::<T>()?;
			if p.peek::<Comma>() {
				let checkpoint = p.checkpoint();
				let comma = p.parse::<Comma>()?;
				if !<T>::peek(p, p.peek_n(1)) {
					p.rewind(checkpoint);
					items.items.push((item, None));
					break;
				}
				items.items.push((item, Some(comma)));
			} else {
				items.items.push((item, None));
				break;
			}
		}
		if MIN > items.len() {
			p.parse::<Comma>()?;
		}
		Ok(items)
	}
}

impl<'a, T: ToCursors, const MIN: usize> ToCursors for CommaSeparated<'a, T, MIN> {
	fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
		ToCursors::to_cursors(&self.items, s);
	}

	#[inline]
	fn has_cursors(&self) -> bool {
		self.items.has_cursors()
	}
}

impl<'a, T: SemanticEq, const MIN: usize> SemanticEq for CommaSeparated<'a, T, MIN> {
	fn semantic_eq(&self, other: &Self, tokens: &Tokens, source_text: &str) -> bool {
		self.items.semantic_eq(&other.items, tokens, source_text)
	}
}

impl<'a, T: 'a, const MIN: usize> IntoIterator for CommaSeparated<'a, T, MIN> {
	type Item = (T, Option<Comma>);
	type IntoIter = IntoIter<'a, Self::Item>;

	fn into_iter(self) -> Self::IntoIter {
		self.items.into_iter()
	}
}

impl<'a, 'b, T, const MIN: usize> IntoIterator for &'b CommaSeparated<'a, T, MIN> {
	type Item = &'b (T, Option<Comma>);
	type IntoIter = Iter<'b, (T, Option<Comma>)>;

	fn into_iter(self) -> Self::IntoIter {
		self.items.iter()
	}
}

impl<'a, 'b, T, const MIN: usize> IntoIterator for &'b mut CommaSeparated<'a, T, MIN> {
	type Item = &'b mut (T, Option<Comma>);
	type IntoIter = IterMut<'b, (T, Option<Comma>)>;

	fn into_iter(self) -> Self::IntoIter {
		self.items.iter_mut()
	}
}

impl<'a, T, I, const MIN: usize> Index<I> for CommaSeparated<'a, T, MIN>
where
	I: ::core::slice::SliceIndex<[(T, Option<Comma>)]>,
{
	type Output = I::Output;

	#[inline]
	fn index(&self, index: I) -> &Self::Output {
		Index::index(&self.items, index)
	}
}

impl<'a, T, I, const MIN: usize> IndexMut<I> for CommaSeparated<'a, T, MIN>
where
	I: ::core::slice::SliceIndex<[(T, Option<Comma>)]>,
{
	#[inline]
	fn index_mut(&mut self, index: I) -> &mut Self::Output {
		IndexMut::index_mut(&mut self.items, index)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{EmptyAtomSet, Span, T, test_helpers::*};

	#[test]
	fn test_writes() {
		assert_parse!(EmptyAtomSet::ATOMS, CommaSeparated<T![Ident]>, "foo");
		assert_parse!(EmptyAtomSet::ATOMS, CommaSeparated<T![Ident]>, "one,two");
		assert_parse!(EmptyAtomSet::ATOMS, CommaSeparated<T![Ident]>, "one,two,three");
		assert_parse!(EmptyAtomSet::ATOMS, CommaSeparated<(T![Number], CommaSeparated<T![Ident]>)>, "1 foo, 2 bar");
	}

	#[test]
	fn test_spans() {
		assert_parse_span!(
			EmptyAtomSet::ATOMS,
			CommaSeparated<T![Ident]>,
			r#"
			foo bar
			^^^
		"#
		);
		assert_parse_span!(
			EmptyAtomSet::ATOMS,
			CommaSeparated<T![Ident]>,
			r#"
			foo, bar, baz 1
			^^^^^^^^^^^^^
		"#
		);
	}

	#[test]
	fn test_empty_span_is_dummy() {
		let alloc = Arena::default();
		let empty = CommaSeparated::<T![Ident], 0>::new_in(&alloc);
		assert_eq!(empty.to_span(&crate::Tokens::empty(&alloc)), Span::DUMMY);
	}

	#[test]
	fn test_peek() {
		assert_peek_false!(EmptyAtomSet::ATOMS, CommaSeparated<T![Ident]>, "");
		assert_peek_false!(EmptyAtomSet::ATOMS, CommaSeparated<T![Ident]>, ",");
	}

	#[test]
	fn test_errors() {
		assert_parse_error!(EmptyAtomSet::ATOMS, CommaSeparated<T![Ident]>, "one,two,three,");
		assert_parse_error!(EmptyAtomSet::ATOMS, CommaSeparated<T![Ident]>, "one two");
		assert_parse_error!(EmptyAtomSet::ATOMS, CommaSeparated<T![Ident], 2>, "one");
		assert_parse_error!(EmptyAtomSet::ATOMS, CommaSeparated<T![Ident], 3>, "one, two");
	}

	fn assert_retained<const MIN: usize>(source_text: &str, keep: &[bool], expected: &str) {
		let alloc = Arena::default();
		let lexer = css_lexer::Lexer::new(&EmptyAtomSet::ATOMS, source_text);
		let mut parser = crate::Parser::new(&alloc, source_text, lexer);
		let result = parser.parse_entirely::<CommaSeparated<T![Ident], MIN>>();
		let mut list = result.output.unwrap();
		let mut keep = keep.iter();
		list.retain_mut(|_, _| *keep.next().unwrap());
		let mut actual = crate::String::new_in(&alloc);
		let writer = crate::CursorWriteSink::new(&mut actual);
		list.to_cursors(&mut crate::CursorToSourceCursorSink::new(&result.tokens, source_text, writer));
		assert_eq!(actual.as_str(), expected);
	}

	#[test]
	fn append_joins_lists_without_a_trailing_comma() {
		let alloc = Arena::default();
		let source = "one,two,three,four";
		let lexer = css_lexer::Lexer::new(&EmptyAtomSet::ATOMS, source);
		let mut parser = crate::Parser::new(&alloc, source, lexer);
		let result = parser.parse_entirely::<CommaSeparated<T![Ident]>>();
		let mut left = result.output.unwrap();
		let mut right = CommaSeparated { items: left.items.split_off(2) };
		let comma = left[1].1.take().unwrap();
		left.append(comma, &mut right);
		assert!(right.is_empty());
		left.append(comma, &mut right);
		right.append(comma, &mut left);
		let mut actual = crate::String::new_in(&alloc);
		let writer = crate::CursorWriteSink::new(&mut actual);
		right.to_cursors(&mut crate::CursorToSourceCursorSink::new(&result.tokens, source, writer));
		assert_eq!(actual.as_str(), source);
	}

	#[test]
	fn test_retain_mut() {
		assert_retained::<1>("one,two,three", &[true, false, true], "one,three");
		assert_retained::<1>("one,two,three", &[true, true, false], "one,two");
		assert_retained::<1>("one,two,three", &[false, false, false], "three");
		assert_retained::<2>("one,two,three", &[false, false, false], "two,three");
	}
}
