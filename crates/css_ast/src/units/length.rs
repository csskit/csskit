use super::prelude::*;
use crate::{Exact, Flex, Percentage};

macro_rules! apply_lengths {
	($ident: ident) => {
		$ident! {
			// https://drafts.csswg.org/css-values/#font-relative-lengths
			Em,
			Rem,
			Ex,
			Rex,
			Cap,
			Rcap,
			Ch,
			Rch,
			Ic,
			Ric,
			Lh,
			Rlh,

			// https://drafts.csswg.org/css-values/#viewport-relative-units
			Vw,
			Svw,
			Lvw,
			Dvw,
			Vh,
			Svh,
			Lvh,
			Dvh,
			Vi,
			Svi,
			Lvi,
			Dvi,
			Vb,
			Svb,
			Lvb,
			Dvb,
			Vmin,
			Svmin,
			Lvmin,
			Dvmin,
			Vmax,
			Svmax,
			Lvmax,
			Dvmax,

			// https://drafts.csswg.org/css-values/#absolute-lengths
			Cm,
			Mm,
			Q,
			In,
			Pc,
			Pt,
			Px,

			// https://www.w3.org/TR/css-contain-3/#container-lengths
			Cqw,
			Cqh,
			Cqi,
			Cqb,
			Cqmin,
			Cqmax,
		}
	};
}

macro_rules! define_length {
	( $($name: ident),+ $(,)* ) => {
		#[node]
		#[derive(Parse, Peek, IntoCursor, SemanticEq, ToCursors, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
		#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
		#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(self))]
		#[derive(csskit_derives::NodeWithMetadata)]
		#[metadata(node_kinds = Dimension, value_kinds = Length)]
		pub enum Length {
			Zero(Exact<T![Number], 0>),
			$(
				#[atom(CssAtomSet::$name)]
				$name(T![Dimension]),
			)+
		}
	}
}
apply_lengths!(define_length);

impl Length {
	const PX_CM: f32 = Self::PX_IN / 2.54;
	const PX_MM: f32 = Self::PX_IN / 25.4;
	const PX_Q: f32 = Self::PX_MM / 4.0;
	const PX_IN: f32 = 96.0;
	const PX_PC: f32 = Self::PX_IN / 6.0;
	const PX_PT: f32 = Self::PX_IN / 72.0;

	pub fn to_px(&self) -> Option<f32> {
		match self {
			Self::Zero(_) => Some(0.0),
			_ => self.px_factor().map(|factor| f32::from(*self) * factor),
		}
	}

	pub(crate) fn unit(&self) -> Option<CssAtomSet> {
		macro_rules! match_unit {
			( $($name: ident),+ $(,)* ) => {
				match self {
					Self::Zero(_) => None,
					$(Self::$name(_) => Some(CssAtomSet::$name),)+
				}
			}
		}
		apply_lengths!(match_unit)
	}

	pub(crate) fn px_factor(&self) -> Option<f32> {
		match self {
			Self::Cm(_) => Some(Self::PX_CM),
			Self::Mm(_) => Some(Self::PX_MM),
			Self::Q(_) => Some(Self::PX_Q),
			Self::In(_) => Some(Self::PX_IN),
			Self::Pc(_) => Some(Self::PX_PC),
			Self::Pt(_) => Some(Self::PX_PT),
			Self::Px(_) => Some(1.0),
			_ => None,
		}
	}
}

impl From<Length> for f32 {
	fn from(val: Length) -> Self {
		macro_rules! match_length {
			( $($name: ident),+ $(,)* ) => {
				match val {
					Length::Zero(_) => 0.0,
					$(Length::$name(f) => f.into()),+
				}
			}
		}
		apply_lengths!(match_length)
	}
}

impl PartialEq<f32> for Length {
	fn eq(&self, other: &f32) -> bool {
		let f: f32 = (*self).into();
		f == *other
	}
}

impl ToNumberValue for Length {
	fn to_number_value(&self) -> Option<f32> {
		Some((*self).into())
	}
}

impl ToNormalisedValue for Length {
	fn to_normalised_value(&self) -> Option<f32> {
		self.to_number_value()
	}
}

#[node]
#[derive(Parse, Peek, IntoCursor, SemanticEq, ToCursors, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum LengthPercentage {
	#[cfg_attr(feature = "visitable", visit(skip))]
	Zero(Exact<T![Number], 0>),
	Length(Length),
	#[cfg_attr(feature = "visitable", visit(skip))]
	Percent(Percentage),
}

impl From<LengthPercentage> for f32 {
	fn from(val: LengthPercentage) -> Self {
		match val {
			LengthPercentage::Zero(_) => 0.0,
			LengthPercentage::Percent(f) => f.into(),
			LengthPercentage::Length(f) => f.into(),
		}
	}
}

impl ToNumberValue for LengthPercentage {
	fn to_number_value(&self) -> Option<f32> {
		Some((*self).into())
	}
}

impl ToNormalisedValue for LengthPercentage {
	fn to_normalised_value(&self) -> Option<f32> {
		self.to_number_value()
	}
}

#[node]
#[derive(Parse, Peek, IntoCursor, SemanticEq, ToCursors, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum LengthPercentageNumber {
	Length(Length),
	#[cfg_attr(feature = "visitable", visit(skip))]
	Percent(Percentage),
	#[cfg_attr(feature = "visitable", visit(skip))]
	Number(T![Number]),
}

impl From<LengthPercentageNumber> for f32 {
	fn from(val: LengthPercentageNumber) -> Self {
		match val {
			LengthPercentageNumber::Length(f) => f.into(),
			LengthPercentageNumber::Percent(f) => f.into(),
			LengthPercentageNumber::Number(f) => f.into(),
		}
	}
}

impl ToNumberValue for LengthPercentageNumber {
	fn to_number_value(&self) -> Option<f32> {
		Some((*self).into())
	}
}

#[node]
#[derive(Parse, Peek, IntoCursor, SemanticEq, ToCursors, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(children))]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum LengthPercentageOrFlex {
	Flex(Flex),
	LengthPercentage(LengthPercentage),
}

impl From<LengthPercentageOrFlex> for f32 {
	fn from(val: LengthPercentageOrFlex) -> Self {
		match val {
			LengthPercentageOrFlex::Flex(f) => f.into(),
			LengthPercentageOrFlex::LengthPercentage(l) => l.into(),
		}
	}
}

impl ToNumberValue for LengthPercentageOrFlex {
	fn to_number_value(&self) -> Option<f32> {
		Some((*self).into())
	}
}

impl ToNormalisedValue for LengthPercentageOrFlex {
	fn to_normalised_value(&self) -> Option<f32> {
		self.to_number_value()
	}
}

#[node]
#[derive(Parse, Peek, ToCursors, IntoCursor, SemanticEq, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum NumberLength {
	#[cfg_attr(feature = "visitable", visit(skip))]
	Number(T![Number]),
	Length(Length),
}

impl From<NumberLength> for f32 {
	fn from(val: NumberLength) -> Self {
		match val {
			NumberLength::Number(n) => n.into(),
			NumberLength::Length(n) => n.into(),
		}
	}
}

impl ToNumberValue for NumberLength {
	fn to_number_value(&self) -> Option<f32> {
		Some((*self).into())
	}
}

impl ToNormalisedValue for NumberLength {
	fn to_normalised_value(&self) -> Option<f32> {
		self.to_number_value()
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::CssAtomSet;
	use css_parse::assert_parse;

	#[test]
	fn test_writes() {
		assert_parse!(CssAtomSet::ATOMS, Length, "10px");
		// Truncates to 7dp
		assert_parse!(CssAtomSet::ATOMS, Length, "1.2345679px");
		// Removes redundant dp
		assert_parse!(CssAtomSet::ATOMS, Length, "-1px");
		// Percent
		assert_parse!(CssAtomSet::ATOMS, LengthPercentage, "1%");
	}

	#[test]
	fn test_to_px() {
		assert_parse!(CssAtomSet::ATOMS, Length, "12px", |length| assert_eq!(length.to_px(), Some(12.0)));
		assert_parse!(CssAtomSet::ATOMS, Length, "1in", |length| assert_eq!(length.to_px(), Some(96.0)));
		assert_parse!(CssAtomSet::ATOMS, Length, "0", |length| assert_eq!(length.to_px(), Some(0.0)));
		assert_parse!(CssAtomSet::ATOMS, Length, "1em", |length| assert_eq!(length.to_px(), None));
	}
}
