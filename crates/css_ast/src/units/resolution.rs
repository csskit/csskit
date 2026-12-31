use super::prelude::*;

/// <https://drafts.csswg.org/css-values/#resolution>
///
/// ```text,ignore
/// <resolution> = <dimension-token>
/// ```
#[node]
#[derive(ToCursors, Parse, Peek, IntoCursor, SemanticEq, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(self))]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(node_kinds = Dimension)]
pub enum Resolution {
	#[atom(CssAtomSet::Dpi)]
	Dpi(T![Dimension]),
	#[atom(CssAtomSet::Dpcm)]
	Dpcm(T![Dimension]),
	#[atom(CssAtomSet::Dppx)]
	Dppx(T![Dimension]),
	#[atom(CssAtomSet::X)]
	X(T![Dimension]),
}

impl From<Resolution> for f32 {
	fn from(res: Resolution) -> Self {
		match res {
			Resolution::Dpi(r) => r.into(),
			Resolution::Dpcm(r) => r.into(),
			Resolution::Dppx(r) => r.into(),
			Resolution::X(r) => r.into(),
		}
	}
}

impl Resolution {
	pub(crate) fn dppx_divisor(&self) -> f32 {
		match self {
			Self::Dpi(_) => 96.0,
			Self::Dpcm(_) => 96.0 / 2.54,
			Self::Dppx(_) | Self::X(_) => 1.0,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::CssAtomSet;
	use css_parse::assert_parse;

	#[test]
	fn test_writes() {
		assert_parse!(CssAtomSet::ATOMS, Resolution, "1dppx");
		assert_parse!(CssAtomSet::ATOMS, Resolution, "1x");
	}
}
