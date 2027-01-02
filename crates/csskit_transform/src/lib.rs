mod transform;
mod transformer;

pub use transform::*;
pub use transformer::*;

pub(crate) mod prelude {
	pub(crate) use crate::{CssMinifierFeature, Transform, Transformer};
	pub(crate) use css_ast::{CssMetadata, NodeVisitor, Visit, visitor};
	pub(crate) use css_parse::NodeWithMetadata;
	pub(crate) use css_parse::ToCursors;
	pub(crate) use visit_flow::{VisitFlow, VisitFlowExt};
}

mod css_minifier;
mod merge_adjacent_rules;
mod reduce_calc_expressions;
mod reduce_charset_rule;
mod reduce_colors;
mod reduce_lengths;
mod reduce_shorthand_values;
mod reduce_time_units;
mod reduce_urls;
mod remove_inert_nodes;
mod remove_overridden_declarations;

pub use css_minifier::*;
pub use merge_adjacent_rules::*;
pub use reduce_calc_expressions::*;
pub use reduce_charset_rule::*;
pub use reduce_colors::*;
pub use reduce_lengths::*;
pub use reduce_shorthand_values::*;
pub use reduce_time_units::*;
pub use reduce_urls::*;
pub use remove_inert_nodes::*;
pub use remove_overridden_declarations::*;

#[cfg(test)]
pub mod test_helpers;
