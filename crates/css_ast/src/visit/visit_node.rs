use css_lexer::Span;
use css_parse::{Cursor, Tokens};

use crate::{CssMetadata, PropertyKind};

use super::NodeId;

pub(crate) trait QueryNodeData {
	/// The source span this node covers. `tokens` is the table it was parsed with.
	fn span(&self, tokens: &Tokens) -> Span;
	/// Metadata for *this node only* (no subtree aggregation).
	fn self_metadata(&self) -> CssMetadata;
	/// Metadata for this node and its entire subtree.
	fn subtree_metadata(&self) -> CssMetadata;
	/// Returns a cursor for the given property kind, if the node has that property.
	fn get_property(&self, kind: PropertyKind, tokens: &Tokens) -> Option<Cursor>;
}

/// Identity of one node within a parsed tree.
///
/// Keys remain valid while the tree lives. They are opaque and meaningful only among nodes from
/// the same tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeKey {
	address: usize,
	node_id: NodeId,
}

impl NodeKey {
	fn of<T: ?Sized>(value: &T, node_id: NodeId) -> Self {
		Self { address: (std::ptr::from_ref(value) as *const ()).addr(), node_id }
	}
}

/// The single node view passed to every [`Visit`](super::Visit) callback.
#[derive(Clone, Copy)]
pub struct VisitNode<'n> {
	span: Span,
	pub node_id: Option<NodeId>,
	rule_root: bool,
	source: Option<&'n dyn QueryNodeData>,
}

impl<'n> VisitNode<'n> {
	/// Construct for a queryable node. For Nodes without `NodeId` or meta see [VisitNode::new_transparent].
	#[inline]
	pub(crate) fn new(node_id: NodeId, rule_root: bool, source: &'n dyn QueryNodeData) -> Self {
		Self { span: Span::DUMMY, node_id: Some(node_id), rule_root, source: Some(source) }
	}

	/// Construct for a "transparent node" (no `NodeId`, no meta).
	#[inline]
	pub fn new_transparent(span: Span) -> Self {
		Self { span, node_id: None, rule_root: false, source: None }
	}

	/// The source span this node covers. `tokens` must be the table which its tree was parsed with.
	#[inline]
	pub fn span(&self, tokens: &Tokens) -> Span {
		self.source.map_or(self.span, |source| source.span(tokens))
	}

	/// The identity of this queryable node, or `None` for a transparent node.
	#[inline]
	pub fn key(&self) -> Option<NodeKey> {
		self.source.zip(self.node_id).map(|(source, node_id)| NodeKey::of(source, node_id))
	}

	/// Aggregated metadata for this node *and its entire subtree*.
	#[inline]
	pub fn subtree_metadata(&self) -> CssMetadata {
		self.source.map(QueryNodeData::subtree_metadata).unwrap_or_default()
	}

	/// Metadata for *this node only* (no subtree aggregation).
	#[inline]
	pub fn self_metadata(&self) -> CssMetadata {
		self.source.map(QueryNodeData::self_metadata).unwrap_or_default()
	}

	/// Aggregated metadata for this node and its subtree, for a stylesheet, style rule or at-rule only.
	///
	/// These nodes hold their block's metadata from parse, so this is cheap. For any other node
	/// [`VisitNode::subtree_metadata`] walks the subtree, so this returns `None` instead. Visitors
	/// that prune by metadata should prune with this.
	#[inline]
	pub fn rule_subtree_metadata(&self) -> Option<CssMetadata> {
		if self.rule_root { Some(self.subtree_metadata()) } else { None }
	}

	/// Retrieve a named property from this node, if present. `tokens` must be the table which its tree was parsed with.
	#[inline]
	pub fn property(&self, kind: PropertyKind, tokens: &Tokens) -> Option<Cursor> {
		self.source.and_then(|s| s.get_property(kind, tokens))
	}
}
