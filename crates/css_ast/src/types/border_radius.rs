use super::prelude::*;
use crate::{CalcableValue, LengthPercentage, NonNegative};

/// <https://drafts.csswg.org/css-borders-4/#typedef-border-radius>
///
/// ```text,ignore
/// <border-radius> = <slash-separated-border-radius-syntax> | <legacy-border-radius-syntax>
/// <slash-separated-border-radius-syntax> = <length-percentage [0,∞]> [ / <length-percentage [0,∞]> ]?
/// <legacy-border-radius-syntax> = <length-percentage [0,∞]>{1,2}
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
pub struct BorderRadius<'a>(
	pub NonNegative<CalcableValue<'a, LengthPercentage>>,
	pub Option<T![/]>,
	pub Option<NonNegative<CalcableValue<'a, LengthPercentage>>>,
);

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{CssAtomSet, values::BorderTopLeftRadiusStyleValue};
	use css_parse::{assert_parse, assert_parse_error, assert_parse_recovers};

	#[test]
	fn test_writes() {
		assert_parse!(CssAtomSet::ATOMS, BorderRadius, "0");
		assert_parse!(CssAtomSet::ATOMS, BorderRadius, "1px");
		assert_parse!(CssAtomSet::ATOMS, BorderRadius, "1px 2px");
		assert_parse!(CssAtomSet::ATOMS, BorderRadius, "1px / 2px");
	}

	#[test]
	fn test_substitution() {
		assert_parse!(CssAtomSet::ATOMS, BorderRadius, "var(--r)");
		assert_parse!(CssAtomSet::ATOMS, BorderRadius, "calc(1px + 2px)");
		assert_parse!(CssAtomSet::ATOMS, BorderRadius, "1px / var(--y)");
	}

	#[test]
	fn test_rejects_negative() {
		assert_parse_error!(CssAtomSet::ATOMS, BorderRadius, "-1px");
		assert_parse_error!(CssAtomSet::ATOMS, BorderRadius, "-1%");
	}

	#[test]
	fn test_rejects_negative_vertical() {
		assert_parse_error!(CssAtomSet::ATOMS, BorderRadius, "1px -1px");
		assert_parse_error!(CssAtomSet::ATOMS, BorderRadius, "1px / -1px");
	}

	#[test]
	fn test_negative_corner_is_an_error() {
		assert_parse!(CssAtomSet::ATOMS, BorderTopLeftRadiusStyleValue, "1px");
		assert_parse_recovers!(CssAtomSet::ATOMS, BorderTopLeftRadiusStyleValue, "-1px", "-1px");
		assert_parse_recovers!(CssAtomSet::ATOMS, BorderTopLeftRadiusStyleValue, "1px -1px", "1px -1px");
	}

	#[test]
	fn test_accepts_negative_calc() {
		assert_parse!(CssAtomSet::ATOMS, BorderRadius, "calc(-1px)");
	}

	#[test]
	#[cfg(feature = "visitable")]
	fn test_visits() {
		use crate::assert_visits;
		assert_visits!("12%", BorderRadius, LengthPercentage);
		assert_visits!("12% 10px", BorderRadius, LengthPercentage, LengthPercentage, Length);
		assert_visits!("12% / 10px", BorderRadius, LengthPercentage, LengthPercentage, Length);
	}
}
