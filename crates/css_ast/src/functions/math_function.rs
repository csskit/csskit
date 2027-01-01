use super::prelude::*;
use crate::{
	Angle, AngleOrNumber, AngleOrZero, AnglePercentage, AttrFunction, CSSInt, Decibel, EnvFunction, Exact,
	FirstValidFunction, Flex, Frequency, IfFunction, Length, LengthPercentage, LengthPercentageNumber,
	LengthPercentageOrFlex, NonNegative, NonZero, NoneOr, Number, NumberLength, NumberOrInfinity, NumberOrPercentage,
	NumberPercentage, OpacityValue, Percentage, Positive, RandomItemFunction, RandomItemValue, RandomKey,
	RandomKeyArgument, Ranged, Resolution, Semitones, Time, TreeCountingFunction, Unresolved, VarFunction,
	values::is_substitution_function,
};
use css_parse::{SemanticEq, Tokens};

/// ```text,ignore
/// <calc()>  = calc( <calc-sum> )
/// <min()>   = min( <calc-sum># )
/// <max()>   = max( <calc-sum># )
/// <clamp()> = clamp( [ <calc-sum> | none ], <calc-sum>, [ <calc-sum> | none ] )
/// <round()> = round( <rounding-strategy>?, <calc-sum>, <calc-sum>? )
/// <mod()>   = mod( <calc-sum>, <calc-sum> )
/// <rem()>   = rem( <calc-sum>, <calc-sum> )
/// <sin()>   = sin( <calc-sum> )
/// <cos()>   = cos( <calc-sum> )
/// <tan()>   = tan( <calc-sum> )
/// <asin()>  = asin( <calc-sum> )
/// <acos()>  = acos( <calc-sum> )
/// <atan()>  = atan( <calc-sum> )
/// <atan2()> = atan2( <calc-sum>, <calc-sum> )
/// <pow()>   = pow( <calc-sum>, <calc-sum> )
/// <sqrt()>  = sqrt( <calc-sum> )
/// <hypot()> = hypot( <calc-sum># )
/// <log()>   = log( <calc-sum>, <calc-sum>? )
/// <exp()>   = exp( <calc-sum> )
/// <abs()>   = abs( <calc-sum> )
/// <sign()>  = sign( <calc-sum> )
/// <random()> = random( <random-key>? , <calc-sum>, <calc-sum>, <calc-sum>? )
/// <calc-sum> = <calc-product> [ [ '+' | '-' ] <calc-product> ]*
/// <calc-product> = <calc-value> [ [ '*' | / ] <calc-value> ]*
/// <calc-value> = <number> | <dimension> | <percentage> |
///                <calc-keyword> | ( <calc-sum> )
/// <calc-keyword> = e | pi | infinity | -infinity | NaN
/// <rounding-strategy> = nearest | up | down | to-zero | line-width
/// ```
#[node]
#[derive(Parse, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub enum MathFunction<'a, T> {
	CalcFunction(CalcFunction<'a, T>),
	MinFunction(MinFunction<'a, T>),
	MaxFunction(MaxFunction<'a, T>),
	ClampFunction(ClampFunction<'a, T>),
	RoundFunction(RoundFunction<'a, T>),
	ModFunction(Box<'a, ModFunction<'a, T>>),
	RemFunction(Box<'a, RemFunction<'a, T>>),
	SinFunction(SinFunction<'a>),
	CosFunction(CosFunction<'a>),
	TanFunction(TanFunction<'a>),
	AsinFunction(AsinFunction<'a>),
	AcosFunction(AcosFunction<'a>),
	AtanFunction(AtanFunction<'a>),
	Atan2Function(Box<'a, Atan2Function<'a, T>>),
	PowFunction(Box<'a, PowFunction<'a>>),
	SqrtFunction(SqrtFunction<'a>),
	HypotFunction(HypotFunction<'a, T>),
	LogFunction(Box<'a, LogFunction<'a>>),
	ExpFunction(ExpFunction<'a>),
	AbsFunction(AbsFunction<'a, T>),
	SignFunction(SignFunction<'a, T>),
	RandomFunction(Box<'a, RandomFunction<'a, T>>),
}

/// Returns true if the given atom is a CSS math function name.
pub fn is_math_function(atom: CssAtomSet) -> bool {
	matches!(
		atom,
		CssAtomSet::Calc
			| CssAtomSet::Min
			| CssAtomSet::Max
			| CssAtomSet::Clamp
			| CssAtomSet::Round
			| CssAtomSet::Mod
			| CssAtomSet::Rem
			| CssAtomSet::Sin
			| CssAtomSet::Cos
			| CssAtomSet::Tan
			| CssAtomSet::Asin
			| CssAtomSet::Acos
			| CssAtomSet::Atan
			| CssAtomSet::Atan2
			| CssAtomSet::Pow
			| CssAtomSet::Sqrt
			| CssAtomSet::Hypot
			| CssAtomSet::Log
			| CssAtomSet::Exp
			| CssAtomSet::Abs
			| CssAtomSet::Sign
			| CssAtomSet::Random
	)
}

impl<'a, T> Peek<'a> for MathFunction<'a, T> {
	fn peek(p: &Parser<'a>, c: Cursor) -> bool {
		<T![Function]>::peek(p, c) && is_math_function(p.to_atom::<CssAtomSet>(c))
	}
}

#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct CalcFunction<'a, T> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Calc)]
	pub name: Function,
	pub params: CalcSum<'a, T>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct MinFunction<'a, T> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Min)]
	pub name: Function,
	pub params: CommaSeparated<'a, CalcSum<'a, T>>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct MaxFunction<'a, T> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Max)]
	pub name: Function,
	pub params: CommaSeparated<'a, CalcSum<'a, T>>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-clamp>
///
/// ```text,ignore
/// clamp( [ <calc-sum> | none ], <calc-sum>, [ <calc-sum> | none ] )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct ClampFunction<'a, T> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Clamp)]
	pub name: Function,
	pub min: NoneOr<Box<'a, CalcSum<'a, T>>>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub comma_1: Comma,
	pub value: Box<'a, CalcSum<'a, T>>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub comma_2: Comma,
	pub max: NoneOr<Box<'a, CalcSum<'a, T>>>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-round>
///
/// ```text,ignore
/// round( <rounding-strategy>?, <calc-sum>, <calc-sum>? )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct RoundFunction<'a, T> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Round)]
	pub name: Function,
	pub strategy: Option<RoundingStrategy>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub comma_1: Option<Comma>,
	pub value: Box<'a, CalcSum<'a, T>>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub comma_2: Option<Comma>,
	pub step: Option<Box<'a, CalcSum<'a, T>>>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-mod>
///
/// ```text,ignore
/// mod( <calc-sum>, <calc-sum> )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct ModFunction<'a, T> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Mod)]
	pub name: Function,
	pub dividend: CalcSum<'a, T>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub comma: Comma,
	pub divisor: Box<'a, CalcSum<'a, T>>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-rem>
///
/// ```text,ignore
/// rem( <calc-sum>, <calc-sum> )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct RemFunction<'a, T> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Rem)]
	pub name: Function,
	pub dividend: CalcSum<'a, T>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub comma: Comma,
	pub divisor: Box<'a, CalcSum<'a, T>>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-sin>
///
/// ```text,ignore
/// sin( <calc-sum> )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct SinFunction<'a> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Sin)]
	pub name: Function,
	pub params: CalcSum<'a, AngleOrNumber>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-cos>
///
/// ```text,ignore
/// cos( <calc-sum> )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct CosFunction<'a> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Cos)]
	pub name: Function,
	pub params: CalcSum<'a, AngleOrNumber>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-tan>
///
/// ```text,ignore
/// tan( <calc-sum> )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct TanFunction<'a> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Tan)]
	pub name: Function,
	pub params: CalcSum<'a, AngleOrNumber>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-asin>
///
/// ```text,ignore
/// asin( <calc-sum> )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct AsinFunction<'a> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Asin)]
	pub name: Function,
	pub params: CalcSum<'a, Number>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-acos>
///
/// ```text,ignore
/// acos( <calc-sum> )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct AcosFunction<'a> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Acos)]
	pub name: Function,
	pub params: CalcSum<'a, Number>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-atan>
///
/// ```text,ignore
/// atan( <calc-sum> )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct AtanFunction<'a> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Atan)]
	pub name: Function,
	pub params: CalcSum<'a, Number>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-atan2>
///
/// ```text,ignore
/// atan2( <calc-sum>, <calc-sum> )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct Atan2Function<'a, T> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Atan2)]
	pub name: Function,
	pub y: CalcSum<'a, T>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub comma: Comma,
	pub x: Box<'a, CalcSum<'a, T>>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-pow>
///
/// ```text,ignore
/// pow( <calc-sum>, <calc-sum> )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct PowFunction<'a> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Pow)]
	pub name: Function,
	pub base: CalcSum<'a, Number>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub comma: Comma,
	pub exponent: Box<'a, CalcSum<'a, Number>>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-sqrt>
///
/// ```text,ignore
/// sqrt( <calc-sum> )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct SqrtFunction<'a> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Sqrt)]
	pub name: Function,
	pub params: CalcSum<'a, Number>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-hypot>
///
/// ```text,ignore
/// hypot( <calc-sum># )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct HypotFunction<'a, T> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Hypot)]
	pub name: Function,
	pub params: CommaSeparated<'a, CalcSum<'a, T>>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-log>
///
/// ```text,ignore
/// log( <calc-sum>, <calc-sum>? )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct LogFunction<'a> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Log)]
	pub name: Function,
	pub value: CalcSum<'a, Number>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub comma: Option<Comma>,
	pub base: Option<Box<'a, CalcSum<'a, Number>>>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-exp>
///
/// ```text,ignore
/// exp( <calc-sum> )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct ExpFunction<'a> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Exp)]
	pub name: Function,
	pub params: CalcSum<'a, Number>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-abs>
///
/// ```text,ignore
/// abs( <calc-sum> )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct AbsFunction<'a, T> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Abs)]
	pub name: Function,
	pub params: CalcSum<'a, T>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#funcdef-sign>
///
/// ```text,ignore
/// sign( <calc-sum> )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct SignFunction<'a, T> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Sign)]
	pub name: Function,
	pub params: CalcSum<'a, T>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-5/#random>
///
/// ```text,ignore
/// random( <random-key>? , <calc-sum>, <calc-sum>, <calc-sum>? )
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub struct RandomFunction<'a, T> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[atom(CssAtomSet::Random)]
	pub name: Function,
	pub key: RandomFunctionKey<'a>,
	pub min: CalcSum<'a, T>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub comma: Comma,
	pub max: CalcSum<'a, T>,
	pub step: Option<(Comma, CalcSum<'a, T>)>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// The optional `<random-key>` of a [`RandomFunction`], with the comma which follows it.
///
/// A leading substitution function such as `var()` could belong to a key or to a `<calc-sum>`. It belongs to a key
/// only if the arguments would not match without one.
#[node]
#[derive(ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(children))]
#[derive(csskit_derives::NodeWithMetadata)]
pub struct RandomFunctionKey<'a>(pub Option<(RandomKeyArgument<'a>, Comma)>);

impl<'a> RandomFunctionKey<'a> {
	fn is_next(p: &mut Parser<'a>) -> bool {
		let start = p.peek_n(1);
		if RandomKey::peek(p, start) {
			return true;
		}
		if !is_substitution_function(p, start) {
			return false;
		}
		let checkpoint = p.checkpoint();
		let is_key = Self::substitution_is_key(p);
		p.rewind(checkpoint);
		is_key
	}

	/// Consumes the arguments, so the caller must rewind.
	fn substitution_is_key(p: &mut Parser<'a>) -> bool {
		let mut depth = 0u32;
		let mut commas = 0;
		let mut in_first_function = true;
		loop {
			let cursor = p.next();
			if cursor == Kind::Eof || depth == 0 && cursor == KindSet::PAIRWISE_END {
				return false;
			}
			if cursor == KindSet::PAIRWISE_START.add(Kind::Function) {
				depth += 1;
			} else if cursor == KindSet::PAIRWISE_END {
				depth -= 1;
				if depth == 0 && in_first_function {
					in_first_function = false;
					let next = p.peek_n(1);
					let ends_argument = next == KindSet::new(&[Kind::Comma, Kind::RightParen, Kind::Eof]);
					let is_operator = next == '+' || next == '-' || next == '*' || next == '/';
					if !ends_argument && !is_operator {
						return true;
					}
				}
			} else if depth == 0 && cursor == Kind::Comma {
				commas += 1;
				if commas == 3 {
					return true;
				}
			}
		}
	}
}

impl<'a> Parse<'a> for RandomFunctionKey<'a> {
	fn parse(p: &mut Parser<'a>) -> ParserResult<Self> {
		if !Self::is_next(p) {
			return Ok(Self(None));
		}
		let start = p.peek_n(1);
		let key = p.parse::<RandomKeyArgument>()?;
		if let RandomItemValue::Unresolved(value) = &key.0
			&& value.substitutions.is_none()
		{
			return Err(Diagnostic::new(start, Diagnostic::unexpected));
		}
		Ok(Self(Some((key, p.parse::<Comma>()?))))
	}
}

/// <https://drafts.csswg.org/css-values-4/#typedef-calc-sum>
///
/// ```text,ignore
/// <calc-sum> = <calc-product> [ [ '+' | '-' ] <calc-product> ]*
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
pub struct CalcSum<'a, T> {
	pub first: CalcProduct<'a, T>,
	pub rest: Vec<'a, (CalcSumOperator, CalcProduct<'a, T>)>,
}

/// The `+` or `-` operator inside a `<calc-sum>`.
///
/// Per <https://drafts.csswg.org/css-values-4/#calc-syntax>, whitespace is required on both sides
/// of these operators (unlike `*` and `/`), since `1px -2px` (no space before `-`) must lex as two
/// adjacent values rather than a subtraction. This is why `Parse`/`Peek` are hand-written here.
#[node]
#[derive(ToCursors, SemanticEq, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(skip))]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum CalcSumOperator {
	Add(T![+]),
	Subtract(T![-]),
}

impl<'a> Peek<'a> for CalcSumOperator {
	fn peek(p: &Parser<'a>, c: Cursor) -> bool {
		c == Kind::Delim && (c == '+' || c == '-') && p.peek_n_including_whitespace(1) == Kind::Whitespace
	}
}

impl<'a> Parse<'a> for CalcSumOperator {
	fn parse(p: &mut Parser<'a>) -> ParserResult<Self> {
		let c = p.peek_n(1);
		// `+`/`-` in a `<calc-sum>` require whitespace on both sides (spec) and that whitespace is
		// significant: `calc(1px+1px)` is invalid and stripping it would change tokenisation.
		let rules = AssociatedWhitespaceRules::EnforceBefore | AssociatedWhitespaceRules::EnforceAfter;
		let op = if c == '+' {
			Self::Add(p.parse::<T![+]>()?.with_associated_whitespace(rules))
		} else {
			Self::Subtract(p.parse::<T![-]>()?.with_associated_whitespace(rules))
		};
		if p.peek_n_including_whitespace(1) != Kind::Whitespace {
			Err(Diagnostic::new(p.peek_n(1), Diagnostic::unexpected_delim))?;
		}
		Ok(op)
	}
}

/// A single operand of a `<calc-product>`: either a literal `<calc-value>` (number, dimension,
/// percentage, calc-keyword, or parenthesized `<calc-sum>`), or an arbitrary substitution
/// function (`var()`/`env()`/`attr()`/`if()`/`first-valid()`/`random-item()`) per
/// <https://drafts.csswg.org/css-values-5/#arbitrary-substitution-function>.
#[node]
#[derive(Peek, ToCursors, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(children))]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed)]
pub enum CalcOperand<'a, T> {
	Literal(CalcValue<'a, T>),
	Substituted(Box<'a, CalcOperandSubstitutionFunction<'a, T>>),
	#[peek(skip)]
	Unresolved(Box<'a, Unresolved<'a>>),
	#[peek(skip)]
	Bad(Box<'a, Unresolved<'a>>),
}

crate::values::impl_value_slot_parse!(CalcOperand, CalcOperandSubstitutionFunction, CalcValue<T>);

impl<'a, T: SemanticEq> SemanticEq for CalcOperand<'a, T> {
	fn semantic_eq(&self, other: &Self, tokens: &Tokens, source_text: &str) -> bool {
		calc_operand_eq(self, other, tokens, source_text)
	}
}

fn calc_operand_eq<'a, T: SemanticEq>(
	a: &CalcOperand<'a, T>,
	b: &CalcOperand<'a, T>,
	tokens: &Tokens,
	source_text: &str,
) -> bool {
	match (a, b) {
		(CalcOperand::Literal(a), CalcOperand::Literal(b)) => calc_value_eq(a, b, tokens, source_text),
		(CalcOperand::Substituted(a), CalcOperand::Substituted(b)) => {
			calc_operand_substitution_eq(a, b, tokens, source_text)
		}
		(CalcOperand::Unresolved(a), CalcOperand::Unresolved(b)) | (CalcOperand::Bad(a), CalcOperand::Bad(b)) => {
			a.semantic_eq(b, tokens, source_text)
		}
		_ => false,
	}
}

fn calc_value_eq<'a, T: SemanticEq>(
	a: &CalcValue<'a, T>,
	b: &CalcValue<'a, T>,
	tokens: &Tokens,
	source_text: &str,
) -> bool {
	match (a, b) {
		(CalcValue::Number(a), CalcValue::Number(b)) => a.semantic_eq(b, tokens, source_text),
		(CalcValue::Typed(a), CalcValue::Typed(b)) => a.semantic_eq(b, tokens, source_text),
		(CalcValue::Keyword(a), CalcValue::Keyword(b)) => a.semantic_eq(b, tokens, source_text),
		(CalcValue::TreeCounting(a), CalcValue::TreeCounting(b)) => a.semantic_eq(b, tokens, source_text),
		(CalcValue::Parenthesized(a), CalcValue::Parenthesized(b)) => calc_in_parens_eq(a, b, tokens, source_text),
		_ => false,
	}
}

fn calc_in_parens_eq<'a, T: SemanticEq>(
	a: &CalcInParens<'a, T>,
	b: &CalcInParens<'a, T>,
	tokens: &Tokens,
	source_text: &str,
) -> bool {
	a.open.semantic_eq(&b.open, tokens, source_text) && calc_sum_eq(&a.sum, &b.sum, tokens, source_text)
}

fn calc_sum_eq<'a, T: SemanticEq>(a: &CalcSum<'a, T>, b: &CalcSum<'a, T>, tokens: &Tokens, source_text: &str) -> bool {
	if a.rest.len() != b.rest.len() {
		return false;
	}
	calc_product_eq(&a.first, &b.first, tokens, source_text)
		&& a.rest.iter().zip(b.rest.iter()).all(|((op_a, p_a), (op_b, p_b))| {
			op_a.semantic_eq(op_b, tokens, source_text) && calc_product_eq(p_a, p_b, tokens, source_text)
		})
}

fn calc_product_eq<'a, T: SemanticEq>(
	a: &CalcProduct<'a, T>,
	b: &CalcProduct<'a, T>,
	tokens: &Tokens,
	source_text: &str,
) -> bool {
	if a.rest.len() != b.rest.len() {
		return false;
	}
	calc_operand_eq(&a.first, &b.first, tokens, source_text)
		&& a.rest.iter().zip(b.rest.iter()).all(|((op_a, p_a), (op_b, p_b))| {
			op_a.semantic_eq(op_b, tokens, source_text) && calc_operand_eq(p_a, p_b, tokens, source_text)
		})
}

fn calc_operand_substitution_eq<'a, T: SemanticEq>(
	a: &CalcOperandSubstitutionFunction<'a, T>,
	b: &CalcOperandSubstitutionFunction<'a, T>,
	tokens: &Tokens,
	source_text: &str,
) -> bool {
	match (a, b) {
		(CalcOperandSubstitutionFunction::Math(a), CalcOperandSubstitutionFunction::Math(b)) => {
			math_function_eq(a, b, tokens, source_text)
		}
		(CalcOperandSubstitutionFunction::Var(a), CalcOperandSubstitutionFunction::Var(b)) => {
			a.semantic_eq(b, tokens, source_text)
		}
		(CalcOperandSubstitutionFunction::Env(a), CalcOperandSubstitutionFunction::Env(b)) => {
			a.semantic_eq(b, tokens, source_text)
		}
		(CalcOperandSubstitutionFunction::Attr(a), CalcOperandSubstitutionFunction::Attr(b)) => {
			a.semantic_eq(b, tokens, source_text)
		}
		(CalcOperandSubstitutionFunction::If(a), CalcOperandSubstitutionFunction::If(b)) => {
			a.semantic_eq(b, tokens, source_text)
		}
		(CalcOperandSubstitutionFunction::FirstValid(a), CalcOperandSubstitutionFunction::FirstValid(b)) => {
			a.semantic_eq(b, tokens, source_text)
		}
		(CalcOperandSubstitutionFunction::RandomItem(a), CalcOperandSubstitutionFunction::RandomItem(b)) => {
			a.semantic_eq(b, tokens, source_text)
		}
		_ => false,
	}
}

fn math_function_eq<'a, T: SemanticEq>(
	a: &MathFunction<'a, T>,
	b: &MathFunction<'a, T>,
	tokens: &Tokens,
	source_text: &str,
) -> bool {
	use MathFunction::*;
	match (a, b) {
		(CalcFunction(a), CalcFunction(b)) => calc_sum_eq(&a.params, &b.params, tokens, source_text),
		(MinFunction(a), MinFunction(b)) => a.params.semantic_eq(&b.params, tokens, source_text),
		(MaxFunction(a), MaxFunction(b)) => a.params.semantic_eq(&b.params, tokens, source_text),
		(ClampFunction(a), ClampFunction(b)) => {
			calc_sum_or_none_eq(&a.min, &b.min, tokens, source_text)
				&& calc_sum_eq(&a.value, &b.value, tokens, source_text)
				&& calc_sum_or_none_eq(&a.max, &b.max, tokens, source_text)
		}
		(RoundFunction(a), RoundFunction(b)) => {
			a.strategy.semantic_eq(&b.strategy, tokens, source_text)
				&& calc_sum_eq(&a.value, &b.value, tokens, source_text)
				&& calc_sum_opt_eq(&a.step, &b.step, tokens, source_text)
		}
		(ModFunction(a), ModFunction(b)) => {
			calc_sum_eq(&a.dividend, &b.dividend, tokens, source_text)
				&& calc_sum_eq(&a.divisor, &b.divisor, tokens, source_text)
		}
		(RemFunction(a), RemFunction(b)) => {
			calc_sum_eq(&a.dividend, &b.dividend, tokens, source_text)
				&& calc_sum_eq(&a.divisor, &b.divisor, tokens, source_text)
		}
		(SinFunction(a), SinFunction(b)) => a.semantic_eq(b, tokens, source_text),
		(CosFunction(a), CosFunction(b)) => a.semantic_eq(b, tokens, source_text),
		(TanFunction(a), TanFunction(b)) => a.semantic_eq(b, tokens, source_text),
		(AsinFunction(a), AsinFunction(b)) => a.semantic_eq(b, tokens, source_text),
		(AcosFunction(a), AcosFunction(b)) => a.semantic_eq(b, tokens, source_text),
		(AtanFunction(a), AtanFunction(b)) => a.semantic_eq(b, tokens, source_text),
		(Atan2Function(a), Atan2Function(b)) => a.semantic_eq(b, tokens, source_text),
		(PowFunction(a), PowFunction(b)) => a.semantic_eq(b, tokens, source_text),
		(SqrtFunction(a), SqrtFunction(b)) => a.semantic_eq(b, tokens, source_text),
		(HypotFunction(a), HypotFunction(b)) => a.semantic_eq(b, tokens, source_text),
		(LogFunction(a), LogFunction(b)) => a.semantic_eq(b, tokens, source_text),
		(ExpFunction(a), ExpFunction(b)) => a.semantic_eq(b, tokens, source_text),
		(AbsFunction(a), AbsFunction(b)) => a.semantic_eq(b, tokens, source_text),
		(SignFunction(a), SignFunction(b)) => calc_sum_eq(&a.params, &b.params, tokens, source_text),
		(RandomFunction(a), RandomFunction(b)) => a.semantic_eq(b, tokens, source_text),
		_ => false,
	}
}

fn calc_sum_or_none_eq<'a, T: SemanticEq>(
	a: &NoneOr<Box<'a, CalcSum<'a, T>>>,
	b: &NoneOr<Box<'a, CalcSum<'a, T>>>,
	tokens: &Tokens,
	source_text: &str,
) -> bool {
	match (a, b) {
		(NoneOr::Some(a), NoneOr::Some(b)) => calc_sum_eq(a, b, tokens, source_text),
		(NoneOr::None(_), NoneOr::None(_)) => true,
		_ => false,
	}
}

fn calc_sum_opt_eq<'a, T: SemanticEq>(
	a: &Option<Box<'a, CalcSum<'a, T>>>,
	b: &Option<Box<'a, CalcSum<'a, T>>>,
	tokens: &Tokens,
	source_text: &str,
) -> bool {
	match (a, b) {
		(None, None) => true,
		(Some(a), Some(b)) => calc_sum_eq(a, b, tokens, source_text),
		_ => false,
	}
}

/// A substitution or nested math function appearing in a [`CalcOperand`] slot.
#[node]
#[derive(Peek, Parse, ToCursors, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(children))]
#[derive(csskit_derives::NodeWithMetadata)]
#[metadata(declaration_kinds = Computed, node_kinds = Function)]
pub enum CalcOperandSubstitutionFunction<'a, T> {
	Math(Box<'a, MathFunction<'a, T>>),
	Var(VarFunction<'a, CalcOperand<'a, T>>),
	Env(Box<'a, EnvFunction<'a, CalcOperand<'a, T>>>),
	Attr(Box<'a, AttrFunction<'a>>),
	If(IfFunction<'a, CalcOperand<'a, T>>),
	FirstValid(FirstValidFunction<'a, CalcOperand<'a, T>>),
	RandomItem(Box<'a, RandomItemFunction<'a, CalcOperand<'a, T>>>),
}

/// <https://drafts.csswg.org/css-values-4/#typedef-calc-product>
///
/// ```text,ignore
/// <calc-product> = <calc-value> [ [ '*' | / ] <calc-value> ]*
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
pub struct CalcProduct<'a, T> {
	pub first: CalcOperand<'a, T>,
	pub rest: Vec<'a, (CalcProductOperator, CalcOperand<'a, T>)>,
}

impl<'a, T: SemanticEq> SemanticEq for CalcProduct<'a, T> {
	fn semantic_eq(&self, other: &Self, tokens: &Tokens, source_text: &str) -> bool {
		calc_product_eq(self, other, tokens, source_text)
	}
}

/// The `*` or `/` operator inside a `<calc-product>`. Unlike `+`/`-`, no surrounding whitespace is
/// required.
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(skip))]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum CalcProductOperator {
	Multiply(T![*]),
	Divide(T![/]),
}

/// <https://drafts.csswg.org/css-values-4/#typedef-calc-value>
///
/// ```text,ignore
/// <calc-value> = <number> | <dimension> | <percentage> | <calc-keyword> | ( <calc-sum> )
///              | <sibling-count()> | <sibling-index()>
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(children))]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum CalcValue<'a, T> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	Number(Number),
	Typed(T),
	Keyword(CalcKeyword),
	TreeCounting(TreeCountingFunction),
	Parenthesized(CalcInParens<'a, T>),
}

/// A parenthesized `<calc-sum>`, e.g. the `( 1px + 2px )` in `calc((1px + 2px) * 2)`.
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit)]
#[derive(csskit_derives::NodeWithMetadata)]
pub struct CalcInParens<'a, T> {
	#[cfg_attr(feature = "visitable", visit(skip))]
	pub open: LeftParen,
	pub sum: Box<'a, CalcSum<'a, T>>,
	#[cfg_attr(feature = "visitable", visit(skip))]
	#[semantic_eq(skip)]
	pub close: RightParen,
}

/// <https://drafts.csswg.org/css-values-4/#typedef-calc-keyword>
///
/// ```text,ignore
/// <calc-keyword> = e | pi | infinity | -infinity | NaN
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(skip))]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum CalcKeyword {
	#[atom(CssAtomSet::E)]
	E(Ident),
	#[atom(CssAtomSet::Pi)]
	Pi(Ident),
	#[atom(CssAtomSet::Infinity)]
	Infinity(Ident),
	#[atom(CssAtomSet::_NegInfinity)]
	NegativeInfinity(Ident),
	#[atom(CssAtomSet::NaN)]
	NaN(Ident),
}

/// <https://drafts.csswg.org/css-values-4/#typedef-rounding-strategy>
///
/// ```text,ignore
/// <rounding-strategy> = nearest | up | down | to-zero | line-width
/// ```
#[node]
#[derive(Parse, Peek, ToCursors, SemanticEq, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
#[cfg_attr(feature = "visitable", derive(csskit_derives::Visitable), visit(skip))]
#[derive(csskit_derives::NodeWithMetadata)]
pub enum RoundingStrategy {
	#[atom(CssAtomSet::Nearest)]
	Nearest(Ident),
	#[atom(CssAtomSet::Up)]
	Up(Ident),
	#[atom(CssAtomSet::Down)]
	Down(Ident),
	#[atom(CssAtomSet::ToZero)]
	ToZero(Ident),
	#[atom(CssAtomSet::LineWidth)]
	LineWidth(Ident),
}

const MAX_CALC_TERMS: usize = 4;

/// The unit of a term in a [`ReducedCalc`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalcUnit {
	/// A unitless `<number>`.
	Number,
	/// A dimension or percentage, identified by its unit atom. Absolute lengths are in [`CssAtomSet::Px`], angles
	/// in [`CssAtomSet::Deg`], times in [`CssAtomSet::S`], frequencies in [`CssAtomSet::Hz`] and resolutions in
	/// [`CssAtomSet::Dppx`].
	Dimension(CssAtomSet),
}

/// A math expression reduced to a sum with at most one term per unit, such as `100% - 50px`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReducedCalc {
	terms: [(CalcUnit, f64); MAX_CALC_TERMS],
	len: usize,
	inverted: bool,
}

impl ReducedCalc {
	fn single(unit: CalcUnit, value: f64) -> Self {
		let mut terms = [(CalcUnit::Number, 0.0); MAX_CALC_TERMS];
		terms[0] = (unit, value);
		Self { terms, len: 1, inverted: false }
	}

	fn from_number(value: f64) -> Self {
		Self::single(CalcUnit::Number, value)
	}

	fn from_dimension(unit: CssAtomSet, value: f64) -> Self {
		Self::single(CalcUnit::Dimension(unit), value)
	}

	/// The terms of the sum, in the order their units first appeared.
	pub fn terms(&self) -> &[(CalcUnit, f64)] {
		&self.terms[..self.len]
	}

	/// The unit and value of a sum of exactly one term.
	pub fn as_single(&self) -> Option<(CalcUnit, f64)> {
		match self.terms() {
			[term] if !self.inverted => Some(*term),
			_ => None,
		}
	}

	fn scalar(&self) -> Option<f64> {
		match self.terms() {
			[(CalcUnit::Number, value)] => Some(*value),
			_ => None,
		}
	}

	fn dimension(&self) -> Option<(CssAtomSet, f64)> {
		match self.terms() {
			[
				(
					CalcUnit::Dimension(
						unit @ (CssAtomSet::Px | CssAtomSet::Deg | CssAtomSet::S | CssAtomSet::Hz | CssAtomSet::Dppx),
					),
					value,
				),
			] => Some((*unit, *value)),
			_ => None,
		}
	}

	fn is_number(&self) -> bool {
		self.terms().iter().any(|(unit, _)| *unit == CalcUnit::Number)
	}

	fn as_single_absolute(&self) -> Option<(CalcUnit, f64)> {
		self.as_single().filter(|(unit, _)| *unit != CalcUnit::Dimension(CssAtomSet::Percent))
	}

	fn scale(mut self, factor: f64) -> Self {
		for term in &mut self.terms[..self.len] {
			term.1 *= factor;
		}
		self
	}

	fn map(self, f: impl FnOnce(f64) -> f64) -> Option<Self> {
		let (unit, value) = self.as_single_absolute()?;
		Some(Self::single(unit, f(value)))
	}

	fn add(mut self, other: Self, sign: f64) -> Option<Self> {
		if self.is_number() != other.is_number() || self.inverted || other.inverted {
			return None;
		}
		for &(unit, value) in other.terms() {
			match self.terms[..self.len].iter_mut().find(|(term_unit, _)| *term_unit == unit) {
				Some(term) => term.1 += sign * value,
				None if self.len < MAX_CALC_TERMS => {
					self.terms[self.len] = (unit, sign * value);
					self.len += 1;
				}
				None => return None,
			}
		}
		Some(self)
	}

	fn multiply(self, other: Self) -> Option<Self> {
		match (self.scalar(), other.scalar()) {
			(Some(factor), _) => Some(other.scale(factor)),
			(_, Some(factor)) => Some(self.scale(factor)),
			_ => match (self.dimension(), other.dimension()) {
				(Some((lhs_unit, lhs)), Some((rhs_unit, rhs)))
					if lhs_unit == rhs_unit && self.inverted != other.inverted =>
				{
					Some(Self::single(CalcUnit::Number, lhs * rhs))
				}
				_ => None,
			},
		}
	}

	fn divide(self, other: Self) -> Option<Self> {
		if let Some(divisor) = other.scalar() {
			return (divisor != 0.0).then(|| self.scale(1.0 / divisor));
		}
		let (unit, divisor) = other.dimension().filter(|(_, value)| *value != 0.0)?;
		if let Some(dividend) = self.scalar() {
			return Some(Self {
				inverted: !other.inverted,
				..Self::single(CalcUnit::Dimension(unit), dividend / divisor)
			});
		}
		match self.dimension() {
			Some((dividend_unit, dividend)) if dividend_unit == unit && self.inverted == other.inverted => {
				Some(Self::single(CalcUnit::Number, dividend / divisor))
			}
			_ => None,
		}
	}

	fn pick(self, other: Self, choose: fn(f64, f64) -> f64) -> Option<Self> {
		let ((lhs_unit, lhs), (rhs_unit, rhs)) = (self.as_single_absolute()?, other.as_single_absolute()?);
		(lhs_unit == rhs_unit)
			.then(|| Self::single(lhs_unit, if lhs.is_nan() || rhs.is_nan() { f64::NAN } else { choose(lhs, rhs) }))
	}
}

fn reduce_comparison<'a, T: 'a>(
	sums: &CommaSeparated<'a, CalcSum<'a, T>>,
	leaf: &impl Fn(&T) -> Option<ReducedCalc>,
	choose: fn(f64, f64) -> f64,
) -> Option<ReducedCalc> {
	let mut sums = sums.into_iter().map(|(sum, _)| sum);
	let first = sums.next()?.reduce_with(leaf)?;
	sums.try_fold(first, |acc, sum| acc.pick(sum.reduce_with(leaf)?, choose))
}

/// Converts a typed CSS numeric or dimension leaf into a [`ReducedCalc`] for constant folding.
pub trait ToCalcLeaf {
	/// Returns this value as a single term, with absolute lengths, angles, times, frequencies and resolutions
	/// converted to the canonical unit described by [`CalcUnit::Dimension`].
	/// Returns `None` if the value is not a number, percentage or dimension, such as `infinity`.
	fn to_calc_leaf(&self) -> Option<ReducedCalc>;
}

impl ToCalcLeaf for T![Number] {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		Some(ReducedCalc::from_number(self.value() as f64))
	}
}

impl ToCalcLeaf for CSSInt {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		Some(ReducedCalc::from_number(f32::from(*self) as f64))
	}
}

impl ToCalcLeaf for Percentage {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		Some(ReducedCalc::from_dimension(CssAtomSet::Percent, f32::from(*self) as f64))
	}
}

impl ToCalcLeaf for NumberOrPercentage {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		match self {
			Self::Number(number) => number.to_calc_leaf(),
			Self::Percentage(percentage) => percentage.to_calc_leaf(),
		}
	}
}

impl ToCalcLeaf for NumberPercentage {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		match self {
			Self::Number(number) => number.to_calc_leaf(),
			Self::Percentage(percentage) => percentage.to_calc_leaf(),
		}
	}
}

impl ToCalcLeaf for Length {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		let value = f32::from(*self) as f64;
		match self {
			Self::Zero(zero) => zero.to_calc_leaf(),
			_ => Some(match self.px_factor() {
				Some(factor) => ReducedCalc::from_dimension(CssAtomSet::Px, value * factor as f64),
				None => ReducedCalc::from_dimension(self.unit()?, value),
			}),
		}
	}
}

impl ToCalcLeaf for LengthPercentage {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		match self {
			Self::Zero(zero) => zero.to_calc_leaf(),
			Self::Length(length) => length.to_calc_leaf(),
			Self::Percent(percentage) => percentage.to_calc_leaf(),
		}
	}
}

impl ToCalcLeaf for NumberLength {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		match self {
			Self::Number(number) => number.to_calc_leaf(),
			Self::Length(length) => length.to_calc_leaf(),
		}
	}
}

impl ToCalcLeaf for LengthPercentageNumber {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		match self {
			Self::Number(number) => number.to_calc_leaf(),
			Self::Length(length) => length.to_calc_leaf(),
			Self::Percent(percentage) => percentage.to_calc_leaf(),
		}
	}
}

impl ToCalcLeaf for LengthPercentageOrFlex {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		match self {
			Self::LengthPercentage(length_percentage) => length_percentage.to_calc_leaf(),
			Self::Flex(flex) => flex.to_calc_leaf(),
		}
	}
}

impl ToCalcLeaf for Angle {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		let degrees = f32::from(*self) as f64 * self.degrees_factor() as f64;
		Some(ReducedCalc::from_dimension(CssAtomSet::Deg, degrees))
	}
}

impl ToCalcLeaf for AngleOrZero {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		match self {
			Self::Angle(angle) => angle.to_calc_leaf(),
			Self::Zero(zero) => zero.to_calc_leaf(),
		}
	}
}

impl ToCalcLeaf for AngleOrNumber {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		match self {
			Self::Angle(angle) => angle.to_calc_leaf(),
			Self::Number(number) => number.to_calc_leaf(),
		}
	}
}

impl ToCalcLeaf for AnglePercentage {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		match self {
			Self::Zero(zero) => zero.to_calc_leaf(),
			Self::Angle(angle) => angle.to_calc_leaf(),
			Self::Percent(percentage) => percentage.to_calc_leaf(),
		}
	}
}

impl ToCalcLeaf for Time {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		let seconds = f32::from(*self) as f64 / self.seconds_divisor() as f64;
		Some(ReducedCalc::from_dimension(CssAtomSet::S, seconds))
	}
}

impl ToCalcLeaf for Frequency {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		let hertz = f32::from(*self) as f64 * self.hertz_factor() as f64;
		Some(ReducedCalc::from_dimension(CssAtomSet::Hz, hertz))
	}
}

impl ToCalcLeaf for Resolution {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		let dppx = f32::from(*self) as f64 / self.dppx_divisor() as f64;
		Some(ReducedCalc::from_dimension(CssAtomSet::Dppx, dppx))
	}
}

impl ToCalcLeaf for Flex {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		Some(ReducedCalc::from_dimension(CssAtomSet::Fr, f32::from(*self) as f64))
	}
}

impl ToCalcLeaf for Decibel {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		Some(ReducedCalc::from_dimension(CssAtomSet::Db, f32::from(*self) as f64))
	}
}

impl ToCalcLeaf for Semitones {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		Some(ReducedCalc::from_dimension(CssAtomSet::St, f32::from(*self) as f64))
	}
}

impl ToCalcLeaf for OpacityValue {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		match self {
			Self::Number(number) => number.to_calc_leaf(),
			Self::Percent(percentage) => percentage.to_calc_leaf(),
		}
	}
}

impl ToCalcLeaf for NumberOrInfinity {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		match self {
			Self::Number(number) => number.to_calc_leaf(),
			Self::Infinity(_) | Self::NegInfinity(_) => None,
		}
	}
}

impl<T: ToCalcLeaf, const VALUE: i32> ToCalcLeaf for Exact<T, VALUE> {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		self.0.to_calc_leaf()
	}
}

impl<T: ToCalcLeaf, const MIN: i32, const MAX: i32> ToCalcLeaf for Ranged<T, MIN, MAX> {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		self.0.to_calc_leaf()
	}
}

impl<T: ToCalcLeaf> ToCalcLeaf for NonNegative<T> {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		self.0.to_calc_leaf()
	}
}

impl<T: ToCalcLeaf> ToCalcLeaf for Positive<T> {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		self.0.to_calc_leaf()
	}
}

impl<T: ToCalcLeaf> ToCalcLeaf for NonZero<T> {
	fn to_calc_leaf(&self) -> Option<ReducedCalc> {
		self.0.to_calc_leaf()
	}
}

impl<'a, T: ToCalcLeaf> MathFunction<'a, T> {
	/// Reduces `calc()`, `min()`, `max()`, `clamp()`, `abs()` and `sign()`; see [`MathFunction::reduce_with`].
	pub fn reduce(&self) -> Option<ReducedCalc> {
		self.reduce_with(&ToCalcLeaf::to_calc_leaf)
	}
}

impl<'a, T> MathFunction<'a, T> {
	/// Reduces `calc()`, `min()`, `max()`, `clamp()`, `abs()` and `sign()`, using `leaf` to reduce each typed value.
	/// Returns `None` if the expression depends on a substitution or tree counting function, mixes incompatible
	/// units, divides by zero, compares or takes the sign of a percentage, or uses any other math function.
	pub fn reduce_with(&self, leaf: &impl Fn(&T) -> Option<ReducedCalc>) -> Option<ReducedCalc> {
		self.fold(leaf).filter(|reduced| !reduced.inverted)
	}

	fn fold(&self, leaf: &impl Fn(&T) -> Option<ReducedCalc>) -> Option<ReducedCalc> {
		match self {
			Self::CalcFunction(func) => func.params.fold(leaf),
			Self::MinFunction(func) => reduce_comparison(&func.params, leaf, f64::min),
			Self::MaxFunction(func) => reduce_comparison(&func.params, leaf, f64::max),
			Self::ClampFunction(func) => {
				let mut value = func.value.reduce_with(leaf)?;
				if let NoneOr::Some(max) = &func.max {
					value = value.pick(max.reduce_with(leaf)?, f64::min)?;
				}
				if let NoneOr::Some(min) = &func.min {
					value = value.pick(min.reduce_with(leaf)?, f64::max)?;
				}
				Some(value)
			}
			Self::AbsFunction(func) => func.params.reduce_with(leaf)?.map(f64::abs),
			Self::SignFunction(func) => {
				let reduced = func.params.reduce_with(leaf)?;
				let value = reduced.scalar().or_else(|| reduced.dimension().map(|(_, value)| value))?;
				let sign = if value == 0.0 || value.is_nan() { value } else { value.signum() };
				Some(ReducedCalc::single(CalcUnit::Number, sign))
			}
			_ => None,
		}
	}
}

impl<'a, T> CalcSum<'a, T> {
	/// Reduces this sum, using `leaf` to reduce each typed value; see [`MathFunction::reduce_with`].
	pub fn reduce_with(&self, leaf: &impl Fn(&T) -> Option<ReducedCalc>) -> Option<ReducedCalc> {
		self.fold(leaf).filter(|reduced| !reduced.inverted)
	}

	fn fold(&self, leaf: &impl Fn(&T) -> Option<ReducedCalc>) -> Option<ReducedCalc> {
		self.rest.iter().try_fold(self.first.fold(leaf)?, |acc, (op, product)| {
			let sign = if matches!(op, CalcSumOperator::Add(_)) { 1.0 } else { -1.0 };
			acc.add(product.fold(leaf)?, sign)
		})
	}
}

impl<'a, T> CalcProduct<'a, T> {
	fn fold(&self, leaf: &impl Fn(&T) -> Option<ReducedCalc>) -> Option<ReducedCalc> {
		self.rest.iter().try_fold(self.first.fold(leaf)?, |acc, (op, operand)| {
			let rhs = operand.fold(leaf)?;
			match op {
				CalcProductOperator::Multiply(_) => acc.multiply(rhs),
				CalcProductOperator::Divide(_) => acc.divide(rhs),
			}
		})
	}
}

impl<'a, T> CalcOperand<'a, T> {
	fn fold(&self, leaf: &impl Fn(&T) -> Option<ReducedCalc>) -> Option<ReducedCalc> {
		match self {
			Self::Literal(value) => value.fold(leaf),
			Self::Substituted(func) => match &**func {
				CalcOperandSubstitutionFunction::Math(math) => math.fold(leaf),
				_ => None,
			},
			Self::Unresolved(_) | Self::Bad(_) => None,
		}
	}
}

impl<'a, T> CalcValue<'a, T> {
	fn fold(&self, leaf: &impl Fn(&T) -> Option<ReducedCalc>) -> Option<ReducedCalc> {
		match self {
			Self::Number(number) => number.to_calc_leaf(),
			Self::Typed(typed) => leaf(typed),
			Self::Keyword(keyword) => Some(ReducedCalc::single(
				CalcUnit::Number,
				match keyword {
					CalcKeyword::E(_) => core::f64::consts::E,
					CalcKeyword::Pi(_) => core::f64::consts::PI,
					CalcKeyword::Infinity(_) => f64::INFINITY,
					CalcKeyword::NegativeInfinity(_) => f64::NEG_INFINITY,
					CalcKeyword::NaN(_) => f64::NAN,
				},
			)),
			Self::TreeCounting(_) => None,
			Self::Parenthesized(parens) => parens.sum.fold(leaf),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{CssAtomSet, Length, SubstitutionKinds};
	use css_parse::{NodeWithMetadata, assert_parse, assert_parse_error, assert_peek_false};

	type LengthMathFunction<'a> = MathFunction<'a, Length>;

	fn reduce(source_text: &str) -> Option<std::vec::Vec<(CalcUnit, f64)>> {
		use css_parse::{Arena, Parser};
		let arena = Arena::default();
		let lexer = css_lexer::Lexer::new(&CssAtomSet::ATOMS, source_text);
		let mut parser = Parser::new(&arena, source_text, lexer);
		let math = parser.parse_entirely::<MathFunction<crate::LengthPercentage>>().output.unwrap();
		math.reduce().map(|reduced| reduced.terms().to_vec())
	}

	#[test]
	fn test_reduce() {
		let px = CalcUnit::Dimension(CssAtomSet::Px);
		let percent = CalcUnit::Dimension(CssAtomSet::Percent);
		assert_eq!(reduce("calc(1in + 4px)"), Some(vec![(px, 100.0)]));
		assert_eq!(reduce("calc((100% - 50px) / 2)"), Some(vec![(percent, 50.0), (px, -25.0)]));
		assert_eq!(reduce("calc(1 / (1 / 50px))"), Some(vec![(px, 50.0)]));
		assert_eq!(reduce("calc(1in / 48px)"), Some(vec![(CalcUnit::Number, 2.0)]));
		assert_eq!(reduce("min(1in, 100px)"), Some(vec![(px, 96.0)]));
		assert_eq!(reduce("clamp(10px, 50px, 20px)"), Some(vec![(px, 20.0)]));
		assert_eq!(reduce("calc(abs(-5px) + 5px)"), Some(vec![(px, 10.0)]));
		assert_eq!(reduce("sign(-5px)"), Some(vec![(CalcUnit::Number, -1.0)]));
	}

	#[test]
	fn test_reduce_unresolvable() {
		assert_eq!(reduce("calc(1 / 50px)"), None);
		assert_eq!(reduce("calc(10 / 4px)"), None);
		assert_eq!(reduce("calc(2 * (10 / 4px))"), None);
		assert_eq!(reduce("calc(2 * calc(10 / 4px))"), None);
		assert_eq!(reduce("calc(1px / 0)"), None);
		assert_eq!(reduce("calc(1px + 1)"), None);
		assert_eq!(reduce("calc(10px * 1em)"), None);
		assert_eq!(reduce("min(10px, 1em)"), None);
		assert_eq!(reduce("calc(var(--x) + 1px)"), None);
		assert_eq!(reduce("calc(sibling-index() * 1px)"), None);
		assert_eq!(reduce("round(5.5px, 1px)"), None);
		assert_eq!(reduce("min(10%, 20%)"), None);
		assert_eq!(reduce("clamp(10%, 50%, 20%)"), None);
		assert_eq!(reduce("abs(-5%)"), None);
		assert_eq!(reduce("sign(-5%)"), None);
	}

	#[test]
	fn test_to_calc_leaf() {
		macro_rules! assert_leaf {
			($ty:ty, $source:literal, $unit:ident, $expected:expr) => {
				assert_parse!(CssAtomSet::ATOMS, $ty, $source, |node| {
					let (unit, value) = node.to_calc_leaf().unwrap().as_single().unwrap();
					let expected: f64 = $expected;
					assert_eq!(unit, CalcUnit::Dimension(CssAtomSet::$unit));
					assert!((value - expected).abs() < 1e-5, "{} is {value}, expected {expected}", $source);
				});
			};
		}
		assert_leaf!(Length, "1cm", Px, 96.0 / 2.54);
		assert_leaf!(Length, "1mm", Px, 96.0 / 25.4);
		assert_leaf!(Length, "1q", Px, 96.0 / 101.6);
		assert_leaf!(Length, "1in", Px, 96.0);
		assert_leaf!(Length, "1pc", Px, 16.0);
		assert_leaf!(Length, "3pt", Px, 4.0);
		assert_leaf!(Length, "2px", Px, 2.0);
		assert_leaf!(Length, "2em", Em, 2.0);
		assert_leaf!(Length, "2cqw", Cqw, 2.0);
		assert_leaf!(LengthPercentage, "2%", Percent, 2.0);
		assert_leaf!(Angle, "100grad", Deg, 90.0);
		assert_leaf!(Angle, "1rad", Deg, 180.0 / core::f64::consts::PI);
		assert_leaf!(Angle, "1turn", Deg, 360.0);
		assert_leaf!(Angle, "2deg", Deg, 2.0);
		assert_leaf!(Time, "1500ms", S, 1.5);
		assert_leaf!(Time, "2s", S, 2.0);
		assert_leaf!(Frequency, "2khz", Hz, 2000.0);
		assert_leaf!(Frequency, "2hz", Hz, 2.0);
		assert_leaf!(Resolution, "192dpi", Dppx, 2.0);
		assert_leaf!(Resolution, "96dpcm", Dppx, 2.54);
		assert_leaf!(Resolution, "2dppx", Dppx, 2.0);
		assert_leaf!(Resolution, "2x", Dppx, 2.0);
		assert_leaf!(Flex, "2fr", Fr, 2.0);
		assert_leaf!(Decibel, "2db", Db, 2.0);
		assert_leaf!(Semitones, "2st", St, 2.0);
	}

	#[test]
	fn test_to_calc_leaf_precision_and_zero() {
		assert_parse!(CssAtomSet::ATOMS, Time, "1ms", |time| {
			assert_eq!(time.to_calc_leaf().unwrap().as_single(), Some((CalcUnit::Dimension(CssAtomSet::S), 0.001)));
		});
		assert_parse!(CssAtomSet::ATOMS, Length, "-0", |length| {
			let (unit, value) = length.to_calc_leaf().unwrap().as_single().unwrap();
			assert_eq!(unit, CalcUnit::Number);
			assert!(value == 0.0 && value.is_sign_negative());
		});
		assert_parse!(CssAtomSet::ATOMS, NumberOrInfinity, "infinity", |value| {
			assert_eq!(value.to_calc_leaf(), None);
		});
	}

	#[test]
	fn test_calc_functions() {
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(2 + 3)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "min(1, 2)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "max(3, 4)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "clamp(0, 5, 10)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "round(5.5)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "abs(-5)");
	}

	#[test]
	fn test_clamp() {
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "clamp(none, 5px, 10px)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "clamp(0px, 5px, none)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "clamp(1px, 2px, 3px)");
	}

	#[test]
	fn test_round() {
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "round(5.5, 2)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "round(up, 5.5)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "round(nearest, 5.5, 2)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "round(to-zero, 5.5)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "round(line-width, 5.5)");
	}

	#[test]
	fn test_mod_rem() {
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "mod(18, 5)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "rem(18, 5)");
	}

	#[test]
	fn test_trig_and_exponential() {
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "sin(45deg)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "cos(45deg)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "tan(45deg)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "asin(0.5)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "acos(0.5)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "atan(0.5)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "atan2(1, 1)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "pow(2, 3)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "sqrt(2)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "hypot(1, 2, 3)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "log(8, 2)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "log(8)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "exp(1)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "sign(-5)");
	}

	#[test]
	fn test_calc_keywords() {
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(e)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(pi)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(infinity)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(-infinity)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(NaN)");
	}

	#[test]
	fn test_calc_nesting_and_precedence() {
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(1px + 2px * 3)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc((1px + 2px) * 3)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(1px * 2 / 3)");
	}

	#[test]
	fn test_calc_substitution() {
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(var(--foo) * 2)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(1px + var(--foo))");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(var(--foo, 1px) + var(--bar, 2px))");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "min(var(--foo), 10px)");
	}

	#[test]
	fn test_calc_nested_math_function() {
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(min(1px, 2px) + 3px)");
	}

	#[test]
	fn test_calc_tree_counting_functions() {
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(sibling-index() * 10px)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(10px * sibling-count())");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "min(sibling-index(), 4)");
	}

	#[test]
	fn test_random() {
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "random(0px, 100px)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "random(0px, 100px, 3px)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "random(10 * 100px, 200em / 2)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "random(auto, 0px, 100px)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "random(fixed 0.5, 0px, 100px, 3px)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "random(--foo element-scoped ua-width-1, 0px, 100px)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "random(var(--min), var(--max))");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(2 * random(--foo, 0px, 100px))");
		assert_eq!(reduce("random(1px, 1px)"), None);
	}

	#[test]
	fn test_random_substituted_keys() {
		macro_rules! assert_key_and_step {
			($source:literal, $has_key:literal, $has_step:literal) => {
				assert_key_and_step!($source, $has_key, $has_step, SubstitutionKinds::Var);
			};
			($source:literal, $has_key:literal, $has_step:literal, $kinds:expr) => {
				assert_parse!(CssAtomSet::ATOMS, RandomFunction<Length>, $source, |node| {
					assert_eq!((node.key.0.is_some(), node.step.is_some()), ($has_key, $has_step), $source);
					assert_eq!(node.metadata().substitutions, $kinds, $source);
				});
			};
		}
		assert_key_and_step!("random(var(--key), 1px, 2px, 3px)", true, true);
		assert_key_and_step!("random(var(--key, a, b), 1px, 2px, 3px)", true, true);
		assert_key_and_step!("random(--foo var(--scope), 1px, 2px)", true, false);
		assert_key_and_step!("random(var(--scope) --foo, 1px, 2px)", true, false);
		assert_key_and_step!("random(var(--name) var(--scope), 1px, 2px, 3px)", true, true);
		assert_key_and_step!("random(fixed var(--base), 1px, 2px)", true, false);
		assert_key_and_step!("random(var(--min), 1px, 2px)", false, true);
		assert_key_and_step!("random(var(--min, 1px), 2px)", false, false);
		assert_key_and_step!("random(var(--min) * 2, 1px, 2px)", false, true);
		assert_key_and_step!("random(var(--min) + 2px, max(1px, 2px, 3px, 4px))", false, false);
		assert_key_and_step!("random(--foo --f(), 1px, 2px)", true, false, SubstitutionKinds::CustomFunction);
		assert_key_and_step!("random(--f(a, b), 1px, 2px, 3px)", true, true, SubstitutionKinds::CustomFunction);
		assert_key_and_step!("random(--f() --foo, 1px, 2px)", true, false, SubstitutionKinds::CustomFunction);
		assert_key_and_step!("random(--foo inherit(--scope), 1px, 2px)", true, false, SubstitutionKinds::Inherit);
		assert_key_and_step!("random(--foo inh\\65rit(--scope), 1px, 2px)", true, false, SubstitutionKinds::Inherit);
	}

	#[test]
	fn test_random_errors() {
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "random()");
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "random(1px)");
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "random(1px,)");
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "random(,1px)");
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "random(1px, 2px,)");
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "random(1px, 2px, 1px,)");
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "random(foo, 1px, 2px)");
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "random(--foo --bar, 1px, 2px)");
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "random(element-scoped 1px, 2px)");
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "random(fixed 0.5 --foo, 1px, 2px)");
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "random(fixed -1, 1px, 2px)");
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "random(10deg, 20deg)");
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "random({var(--key)}, 1px, 2px)");
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "random(var(--key) !, 1px, 2px)");
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "random(var(--key), 1px, 2px, 3px, 4px)");
	}

	#[test]
	fn test_calc_operator_whitespace_sensitivity() {
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(1px + -2px)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(1px*2)");
		assert_parse!(CssAtomSet::ATOMS, LengthMathFunction, "calc(1px/2)");
	}

	#[test]
	fn test_calc_errors() {
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "calc(1px -2px)");
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "calc()");
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "clamp(1px, 2px)");
		assert_parse_error!(CssAtomSet::ATOMS, LengthMathFunction, "calc(1px + 10%)");
		assert_peek_false!(CssAtomSet::ATOMS, LengthMathFunction, "--calc(1px)");
	}
}
