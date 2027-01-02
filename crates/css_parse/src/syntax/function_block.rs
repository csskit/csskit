use super::prelude::*;
use crate::{ComponentValues, Result};

#[node]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
pub struct FunctionBlock<'a> {
	pub name: T![Function],
	pub params: ComponentValues<'a>,
	pub close: T![')'],
}

impl<'a> Peek<'a> for FunctionBlock<'a> {
	const PEEK_KINDSET: KindSet = KindSet::new(&[Kind::Function]);
}

// https://drafts.csswg.org/css-syntax-3/#consume-function
impl<'a> Parse<'a> for FunctionBlock<'a> {
	fn parse(p: &mut Parser<'a>) -> Result<Self> {
		let name = p.parse::<T![Function]>()?;
		let stop = p.set_stop(KindSet::new(&[Kind::RightParen]));
		let params = p.parse_infallible::<ComponentValues>();
		p.set_stop(stop);
		let close = p.parse_if_peek::<T![')']>()?.unwrap_or_else(|| <T![')']>::missing(p));
		Ok(Self { name, params, close })
	}
}

impl<'a> ToCursors for FunctionBlock<'a> {
	fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
		ToCursors::to_cursors(&self.name, s);
		if !s.skip_bounded() {
			ToCursors::to_cursors(&self.params, s);
		}
		ToCursors::to_cursors(&self.close, s);
	}

	#[inline]
	fn has_cursors(&self) -> bool {
		true
	}
}

impl<'a> SemanticEq for FunctionBlock<'a> {
	fn semantic_eq(&self, other: &Self, tokens: &Tokens, source_text: &str) -> bool {
		self.name.semantic_eq(&other.name, tokens, source_text)
			&& self.params.semantic_eq(&other.params, tokens, source_text)
			&& self.close.semantic_eq(&other.close, tokens, source_text)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::EmptyAtomSet;
	use crate::test_helpers::*;

	#[test]
	fn test_writes() {
		assert_parse!(EmptyAtomSet::ATOMS, FunctionBlock, "foo(bar)");
		assert_parse!(EmptyAtomSet::ATOMS, FunctionBlock, "foo(bar{})");
	}

	#[test]
	fn test_missing_close_recovers() {
		assert_parse_recovers!(EmptyAtomSet::ATOMS, FunctionBlock, "foo(bar", "foo(bar)");
		assert_parse_recovers!(EmptyAtomSet::ATOMS, FunctionBlock, "foo(bar(baz", "foo(bar(baz))");
	}
}
