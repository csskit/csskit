use super::prelude::*;
use crate::{
	CalcableValue, LengthPercentage, PositionFour, PositionHorizontal, PositionHorizontalKeyword, PositionOne,
	PositionTwo, PositionVertical, PositionVerticalKeyword,
};

/// <https://drafts.csswg.org/css-backgrounds-4/#typedef-bg-position>
///
/// ```text,ignore
/// <bg-position> = <position> | <position-three>
/// <position-three> = [
///   [ left | center | right ] && [ [ top | bottom ] <length-percentage> ]
/// |
///   [ [ left | right ] <length-percentage> ] && [ top | center | bottom ]
/// ]
/// ```
///
/// Extends `<position>` with 3-value forms only valid in `background-position`.
#[node]
#[derive(ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(self))]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum BgPosition<'a> {
	/// Single value syntax
	One(PositionOne<'a>),
	/// Two value syntax
	Two(PositionTwo<'a>),
	/// Three value syntax where the Horizontal axis may be "center"
	ThreeHorizontal(PositionHorizontal<'a>, PositionVerticalKeyword, CalcableValue<'a, LengthPercentage>),
	/// Three value syntax where the Vertical axis may be "center"
	ThreeVertical(PositionHorizontalKeyword, CalcableValue<'a, LengthPercentage>, PositionVertical<'a>),
	/// Four value syntax
	Four(PositionFour<'a>),
}

impl<'a> Peek<'a> for BgPosition<'a> {
	const PEEK_KINDSET: KindSet = PositionOne::PEEK_KINDSET;

	#[inline]
	fn peek(p: &Parser<'a>, c: Cursor) -> bool {
		PositionOne::peek(p, c)
	}
}

impl<'a> Parse<'a> for BgPosition<'a> {
	fn parse(p: &mut Parser<'a>) -> ParserResult<Self> {
		let first = p.parse::<PositionOne>()?;
		if !p.peek::<PositionOne>() {
			return Ok(Self::One(first));
		}

		let second_c = p.peek_n(1);
		let second = p.parse::<PositionOne>()?;
		if !p.peek::<PositionOne>() {
			return Ok(Self::Two(PositionTwo::from_two(p, first, second, second_c)?));
		}

		if let Some(h_kw) = first.to_horizontal_keyword() {
			if let PositionOne::LengthPercentage(lp) = &second {
				// `H L ? ...` — three-value or four-value
				let third_c = p.peek_n(1);
				let third = p.parse::<PositionOne>()?;
				if let Some(v) = third.to_vertical() {
					let fourth = if third.to_vertical_keyword().is_some() {
						p.parse_if_peek::<CalcableValue<LengthPercentage>>()?
					} else {
						None
					};
					match (fourth, third.to_vertical_keyword()) {
						// Four-value physical: `left 10px bottom 20px`
						(Some(fourth), Some(v_kw)) => {
							return Ok(Self::Four(PositionFour::Physical(h_kw, lp.clone(), v_kw, fourth)));
						}
						// Three-value: `left 10px center`
						(None, _) => return Ok(Self::ThreeVertical(h_kw, lp.clone(), v)),
						_ => {}
					}
				}
				Err(Diagnostic::new(third_c, Diagnostic::unexpected))?
			} else if let Some(v_kw) = second.to_vertical_keyword() {
				// `H V L` — three-value: `left bottom 10px`
				let third = p.parse::<CalcableValue<LengthPercentage>>()?;
				return Ok(Self::ThreeHorizontal(PositionHorizontal::from_keyword(h_kw), v_kw, third));
			}
			Err(Diagnostic::new(second_c, Diagnostic::unexpected))?
		} else if let PositionOne::Center(t) = first {
			if let Some(v_kw) = second.to_vertical_keyword() {
				// Three-value: `center bottom 10px`
				let third = p.parse::<CalcableValue<LengthPercentage>>()?;
				return Ok(Self::ThreeHorizontal(PositionHorizontal::Center(t), v_kw, third));
			} else if let Some(v) = second.to_vertical() {
				return Ok(Self::Two(PositionTwo::Physical(PositionHorizontal::Center(t), v)));
			}
			Err(Diagnostic::new(second_c, Diagnostic::unexpected))?
		} else {
			// Vertical keyword first — could be reversed four-value handled by Position::Four
			// e.g. `bottom 20px left 10px`
			Ok(Self::Four(PositionFour::from_four(p, first, second, second_c)?))
		}
	}
}

impl<'a> PositionHorizontal<'a> {
	pub(crate) fn from_keyword(kw: PositionHorizontalKeyword) -> Self {
		match kw {
			PositionHorizontalKeyword::Left(t) => Self::Left(t),
			PositionHorizontalKeyword::Right(t) => Self::Right(t),
			PositionHorizontalKeyword::XStart(t) => Self::XStart(t),
			PositionHorizontalKeyword::XEnd(t) => Self::XEnd(t),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::CssAtomSet;
	use css_parse::{assert_parse, assert_parse_error, assert_parse_span, assert_peek_false};

	#[test]
	fn span_covers_values_written_vertical_first() {
		assert_parse_span!(
			CssAtomSet::ATOMS,
			BgPosition,
			r#"
				top calc(1px + 2px) right
				^^^^^^^^^^^^^^^^^^^^^^^^^
		"#
		);
	}

	#[test]
	fn test_writes() {
		assert_parse!(CssAtomSet::ATOMS, BgPosition, "center");
		assert_parse!(CssAtomSet::ATOMS, BgPosition, "left");
		assert_parse!(CssAtomSet::ATOMS, BgPosition, "50%");
		assert_parse!(CssAtomSet::ATOMS, BgPosition, "center center");
		assert_parse!(CssAtomSet::ATOMS, BgPosition, "left top");
		assert_parse!(CssAtomSet::ATOMS, BgPosition, "0 0");
		assert_parse!(CssAtomSet::ATOMS, BgPosition, "-80px 0");
		assert_parse!(CssAtomSet::ATOMS, BgPosition, "right 8px bottom 20px");
		assert_parse!(CssAtomSet::ATOMS, BgPosition, "left 10px top");
		assert_parse!(CssAtomSet::ATOMS, BgPosition, "left 10px bottom");
		assert_parse!(CssAtomSet::ATOMS, BgPosition, "right 10px center");
		assert_parse!(CssAtomSet::ATOMS, BgPosition, "center bottom 10px");
		assert_parse!(CssAtomSet::ATOMS, BgPosition, "left bottom 10px");
	}

	#[test]
	fn test_errors() {
		assert_peek_false!(CssAtomSet::ATOMS, BgPosition, "");
		assert_parse_error!(CssAtomSet::ATOMS, BgPosition, "left left");
		assert_parse_error!(CssAtomSet::ATOMS, BgPosition, "top top");
	}
}
