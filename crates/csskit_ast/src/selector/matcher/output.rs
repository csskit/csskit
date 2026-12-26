use super::PropertyValues;
use css_ast::visit::{NodeId, NodeKey};
use css_lexer::Span;
use indexmap::IndexSet;

/// A unique match identified by span and node type.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MatchOutput {
	/// The source span of the matched node.
	pub span: Span,
	/// The type of the matched node.
	pub node_id: NodeId,
	/// Identity of the matched node, absent for synthetic matches.
	pub node_key: Option<NodeKey>,
	/// Property values for the matched node (used for diagnostic attr() function).
	pub properties: PropertyValues,
	/// Size of the matched node (number of children, declarations, selectors, etc.).
	pub size: u16,
}

pub type Matches = IndexSet<MatchOutput>;
