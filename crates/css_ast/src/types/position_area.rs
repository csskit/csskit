use super::prelude::*;

/// <https://drafts.csswg.org/css-anchor-position-1/#typedef-position-area>
///
/// ```text,ignore
/// <position-area> = [
///   [ left | center | right | span-left | span-right
///   | x-start | x-end | span-x-start | span-x-end
///   | x-self-start | x-self-end | span-x-self-start | span-x-self-end
///   | span-all ]
///   ||
///   [ top | center | bottom | span-top | span-bottom
///   | y-start | y-end | span-y-start | span-y-end
///   | y-self-start | y-self-end | span-y-self-start | span-y-self-end
///   | span-all ]
/// |
///   [ block-start | center | block-end | span-block-start | span-block-end | span-all ]
///   ||
///   [ inline-start | center | inline-end | span-inline-start | span-inline-end
///   | span-all ]
/// |
///   [ self-block-start | center | self-block-end | span-self-block-start
///   | span-self-block-end | span-all ]
///   ||
///   [ self-inline-start | center | self-inline-end | span-self-inline-start
///   | span-self-inline-end | span-all ]
/// |
///   [ start | center | end | span-start | span-end | span-all ]{1,2}
/// |
///   [ self-start | center | self-end | span-self-start | span-self-end | span-all ]{1,2}
/// ]
/// ```
#[node]
#[derive(ToCursors, ToSpan, SemanticEq, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(self))]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum PositionArea {
	Physical(Option<PositionAreaPhsyicalHorizontal>, Option<PositionAreaPhsyicalVertical>),
	Logical(Option<PositionAreaBlock>, Option<PositionAreaInline>),
	SelfLogical(Option<PositionAreaSelfBlock>, Option<PositionAreaSelfInline>),
	Position(PositionAreaPosition, Option<PositionAreaPosition>),
	SelfPosition(PositionAreaSelfPosition, Option<PositionAreaSelfPosition>),
}

impl<'a> Peek<'a> for PositionArea {
	const PEEK_KINDSET: KindSet = PositionAreaPhsyicalVertical::PEEK_KINDSET
		.combine(PositionAreaPhsyicalHorizontal::PEEK_KINDSET)
		.combine(PositionAreaBlock::PEEK_KINDSET)
		.combine(PositionAreaInline::PEEK_KINDSET)
		.combine(PositionAreaSelfBlock::PEEK_KINDSET)
		.combine(PositionAreaSelfInline::PEEK_KINDSET)
		.combine(PositionAreaPosition::PEEK_KINDSET)
		.combine(PositionAreaSelfPosition::PEEK_KINDSET);

	#[inline]
	fn peek<I>(p: &Parser<'a, I>, c: Cursor) -> bool
	where
		I: Iterator<Item = Cursor> + Clone,
	{
		PositionAreaPhsyicalVertical::peek(p, c)
			|| PositionAreaPhsyicalHorizontal::peek(p, c)
			|| PositionAreaBlock::peek(p, c)
			|| PositionAreaInline::peek(p, c)
			|| PositionAreaSelfBlock::peek(p, c)
			|| PositionAreaSelfInline::peek(p, c)
			|| PositionAreaPosition::peek(p, c)
			|| PositionAreaSelfPosition::peek(p, c)
	}
}

impl<'a> Parse<'a> for PositionArea {
	fn parse<I>(p: &mut Parser<'a, I>) -> ParserResult<Self>
	where
		I: Iterator<Item = Cursor> + Clone,
	{
		let shared = |c: Cursor| p.equals_atom(c, &CssAtomSet::Center) || p.equals_atom(c, &CssAtomSet::SpanAll);
		let first = p.peek_n(1);
		let leads = !shared(first);
		let decider = if leads { first } else { p.peek_n(2) };
		if shared(decider) {
			Ok(Self::Position(p.parse()?, p.parse_if_peek()?))
		} else if PositionAreaPhsyicalHorizontal::peek(p, decider) {
			let (horizontal, vertical) = parse_pair(p, leads)?;
			Ok(Self::Physical(Some(horizontal), vertical))
		} else if PositionAreaPhsyicalVertical::peek(p, decider) {
			let (vertical, horizontal) = parse_pair(p, leads)?;
			Ok(Self::Physical(horizontal, Some(vertical)))
		} else if PositionAreaBlock::peek(p, decider) {
			let (block, inline) = parse_pair(p, leads)?;
			Ok(Self::Logical(Some(block), inline))
		} else if PositionAreaInline::peek(p, decider) {
			let (inline, block) = parse_pair(p, leads)?;
			Ok(Self::Logical(block, Some(inline)))
		} else if PositionAreaSelfBlock::peek(p, decider) {
			let (block, inline) = parse_pair(p, leads)?;
			Ok(Self::SelfLogical(Some(block), inline))
		} else if PositionAreaSelfInline::peek(p, decider) {
			let (inline, block) = parse_pair(p, leads)?;
			Ok(Self::SelfLogical(block, Some(inline)))
		} else if PositionAreaSelfPosition::peek(p, decider) {
			Ok(Self::SelfPosition(p.parse()?, p.parse_if_peek()?))
		} else {
			Ok(Self::Position(p.parse()?, p.parse_if_peek()?))
		}
	}
}

fn parse_pair<'a, I, A, B>(p: &mut Parser<'a, I>, leads: bool) -> ParserResult<(A, Option<B>)>
where
	I: Iterator<Item = Cursor> + Clone,
	A: Parse<'a>,
	B: Peek<'a> + Parse<'a>,
{
	if leads {
		Ok((p.parse()?, p.parse_if_peek()?))
	} else {
		let other = p.parse()?;
		Ok((p.parse()?, Some(other)))
	}
}

#[derive(
	Parse, Peek, IntoCursor, ToSpan, SemanticEq, ToCursors, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum PositionAreaPhsyicalHorizontal {
	#[atom(CssAtomSet::Left)]
	Left(T![Ident]),
	#[atom(CssAtomSet::Center)]
	Center(T![Ident]),
	#[atom(CssAtomSet::Right)]
	Right(T![Ident]),
	#[atom(CssAtomSet::SpanLeft)]
	SpanLeft(T![Ident]),
	#[atom(CssAtomSet::SpanRight)]
	SpanRight(T![Ident]),
	#[atom(CssAtomSet::XStart)]
	XStart(T![Ident]),
	#[atom(CssAtomSet::XEnd)]
	XEnd(T![Ident]),
	#[atom(CssAtomSet::SpanXStart)]
	SpanXStart(T![Ident]),
	#[atom(CssAtomSet::SpanXEnd)]
	SpanXEnd(T![Ident]),
	#[atom(CssAtomSet::XSelfStart)]
	XSelfStart(T![Ident]),
	#[atom(CssAtomSet::XSelfEnd)]
	XSelfEnd(T![Ident]),
	#[atom(CssAtomSet::SpanXSelfStart)]
	SpanXSelfStart(T![Ident]),
	#[atom(CssAtomSet::SpanXSelfEnd)]
	SpanXSelfEnd(T![Ident]),
	#[atom(CssAtomSet::SpanAll)]
	SpanAll(T![Ident]),
}

#[derive(
	Parse, Peek, IntoCursor, ToSpan, SemanticEq, ToCursors, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum PositionAreaPhsyicalVertical {
	#[atom(CssAtomSet::Top)]
	Top(T![Ident]),
	#[atom(CssAtomSet::Center)]
	Center(T![Ident]),
	#[atom(CssAtomSet::Bottom)]
	Bottom(T![Ident]),
	#[atom(CssAtomSet::SpanTop)]
	SpanTop(T![Ident]),
	#[atom(CssAtomSet::SpanBottom)]
	SpanBottom(T![Ident]),
	#[atom(CssAtomSet::YStart)]
	YStart(T![Ident]),
	#[atom(CssAtomSet::YEnd)]
	YEnd(T![Ident]),
	#[atom(CssAtomSet::SpanYStart)]
	SpanYStart(T![Ident]),
	#[atom(CssAtomSet::SpanYEnd)]
	SpanYEnd(T![Ident]),
	#[atom(CssAtomSet::YSelfStart)]
	YSelfStart(T![Ident]),
	#[atom(CssAtomSet::YSelfEnd)]
	YSelfEnd(T![Ident]),
	#[atom(CssAtomSet::SpanYSelfStart)]
	SpanYSelfStart(T![Ident]),
	#[atom(CssAtomSet::SpanYSelfEnd)]
	SpanYSelfEnd(T![Ident]),
	#[atom(CssAtomSet::SpanAll)]
	SpanAll(T![Ident]),
}

#[derive(
	Parse, Peek, IntoCursor, ToSpan, SemanticEq, ToCursors, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum PositionAreaBlock {
	#[atom(CssAtomSet::BlockStart)]
	BlockStart(T![Ident]),
	#[atom(CssAtomSet::Center)]
	Center(T![Ident]),
	#[atom(CssAtomSet::BlockEnd)]
	BlockEnd(T![Ident]),
	#[atom(CssAtomSet::SpanBlockStart)]
	SpanBlockStart(T![Ident]),
	#[atom(CssAtomSet::SpanBlockEnd)]
	SpanBlockEnd(T![Ident]),
	#[atom(CssAtomSet::SpanAll)]
	SpanAll(T![Ident]),
}

#[derive(
	Parse, Peek, IntoCursor, ToSpan, SemanticEq, ToCursors, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum PositionAreaInline {
	#[atom(CssAtomSet::InlineStart)]
	InlineStart(T![Ident]),
	#[atom(CssAtomSet::Center)]
	Center(T![Ident]),
	#[atom(CssAtomSet::InlineEnd)]
	InlineEnd(T![Ident]),
	#[atom(CssAtomSet::SpanInlineStart)]
	SpanInlineStart(T![Ident]),
	#[atom(CssAtomSet::SpanInlineEnd)]
	SpanInlineEnd(T![Ident]),
	#[atom(CssAtomSet::SpanAll)]
	SpanAll(T![Ident]),
}

#[derive(
	Parse, Peek, IntoCursor, ToSpan, SemanticEq, ToCursors, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum PositionAreaSelfBlock {
	#[atom(CssAtomSet::SelfBlockStart)]
	SelfBlockStart(T![Ident]),
	#[atom(CssAtomSet::Center)]
	Center(T![Ident]),
	#[atom(CssAtomSet::SelfBlockEnd)]
	SelfBlockEnd(T![Ident]),
	#[atom(CssAtomSet::SpanSelfBlockStart)]
	SpanSelfBlockStart(T![Ident]),
	#[atom(CssAtomSet::SpanSelfBlockEnd)]
	SpanSelfBlockEnd(T![Ident]),
	#[atom(CssAtomSet::SpanAll)]
	SpanAll(T![Ident]),
}

#[derive(
	Parse, Peek, IntoCursor, ToSpan, SemanticEq, ToCursors, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum PositionAreaSelfInline {
	#[atom(CssAtomSet::SelfInlineStart)]
	SelfInlineStart(T![Ident]),
	#[atom(CssAtomSet::Center)]
	Center(T![Ident]),
	#[atom(CssAtomSet::SelfInlineEnd)]
	SelfInlineEnd(T![Ident]),
	#[atom(CssAtomSet::SpanSelfInlineStart)]
	SpanSelfInlineStart(T![Ident]),
	#[atom(CssAtomSet::SpanSelfInlineEnd)]
	SpanSelfInlineEnd(T![Ident]),
	#[atom(CssAtomSet::SpanAll)]
	SpanAll(T![Ident]),
}

#[derive(
	Parse, Peek, IntoCursor, ToSpan, SemanticEq, ToCursors, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum PositionAreaPosition {
	#[atom(CssAtomSet::Start)]
	Start(T![Ident]),
	#[atom(CssAtomSet::Center)]
	Center(T![Ident]),
	#[atom(CssAtomSet::End)]
	End(T![Ident]),
	#[atom(CssAtomSet::SpanStart)]
	SpanStart(T![Ident]),
	#[atom(CssAtomSet::SpanEnd)]
	SpanEnd(T![Ident]),
	#[atom(CssAtomSet::SpanAll)]
	SpanAll(T![Ident]),
}

#[derive(
	Parse, Peek, IntoCursor, ToSpan, SemanticEq, ToCursors, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum PositionAreaSelfPosition {
	#[atom(CssAtomSet::SelfStart)]
	SelfStart(T![Ident]),
	#[atom(CssAtomSet::Center)]
	Center(T![Ident]),
	#[atom(CssAtomSet::SelfEnd)]
	SelfEnd(T![Ident]),
	#[atom(CssAtomSet::SpanSelfStart)]
	SpanSelfStart(T![Ident]),
	#[atom(CssAtomSet::SpanSelfEnd)]
	SpanSelfEnd(T![Ident]),
	#[atom(CssAtomSet::SpanAll)]
	SpanAll(T![Ident]),
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::CssAtomSet;
	use css_parse::{assert_parse, assert_parse_error};

	#[test]
	fn test_ambiguous_first_keyword() {
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "center center", PositionArea::Position(_, Some(_)));
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "center", PositionArea::Position(_, None));
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "span-all", PositionArea::Position(_, None));
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "center top", PositionArea::Physical(Some(_), Some(_)));
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "span-all left", PositionArea::Physical(Some(_), Some(_)));
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "center block-end", PositionArea::Logical(Some(_), Some(_)));
		assert_parse!(
			CssAtomSet::ATOMS,
			PositionArea,
			"span-all self-inline-start",
			PositionArea::SelfLogical(Some(_), Some(_))
		);
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "center self-end", PositionArea::SelfPosition(_, Some(_)));
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "center inline-start", PositionArea::Logical(Some(_), Some(_)));
		assert_parse!(
			CssAtomSet::ATOMS,
			PositionArea,
			"span-all self-block-end",
			PositionArea::SelfLogical(Some(_), Some(_))
		);
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "span-all span-all", PositionArea::Position(_, Some(_)));
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "center /**/ top", PositionArea::Physical(Some(_), Some(_)));
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "top", PositionArea::Physical(None, Some(_)));
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "left", PositionArea::Physical(Some(_), None));
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "center start", PositionArea::Position(_, Some(_)));
	}

	#[test]
	fn test_ambiguous_second_keyword() {
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "top center", PositionArea::Physical(Some(_), Some(_)));
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "left span-all", PositionArea::Physical(Some(_), Some(_)));
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "block-end center", PositionArea::Logical(Some(_), Some(_)));
		assert_parse!(
			CssAtomSet::ATOMS,
			PositionArea,
			"inline-start span-all",
			PositionArea::Logical(Some(_), Some(_))
		);
		assert_parse!(
			CssAtomSet::ATOMS,
			PositionArea,
			"self-inline-end center",
			PositionArea::SelfLogical(Some(_), Some(_))
		);
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "start center", PositionArea::Position(_, Some(_)));
		assert_parse!(
			CssAtomSet::ATOMS,
			PositionArea,
			"self-block-start center",
			PositionArea::SelfLogical(Some(_), Some(_))
		);
		assert_parse!(CssAtomSet::ATOMS, PositionArea, "self-start span-all", PositionArea::SelfPosition(_, Some(_)));
	}

	#[test]
	fn test_errors() {
		assert_parse_error!(CssAtomSet::ATOMS, PositionArea, "start top");
		assert_parse_error!(CssAtomSet::ATOMS, PositionArea, "center top bottom");
		assert_parse_error!(CssAtomSet::ATOMS, PositionArea, "top center left");
		assert_parse_error!(CssAtomSet::ATOMS, PositionArea, "center 1px");
		assert_parse_error!(CssAtomSet::ATOMS, PositionArea, "top bottom");
	}
}
