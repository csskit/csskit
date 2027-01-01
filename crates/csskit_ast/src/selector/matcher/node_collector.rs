use super::{NodeData, SelectorBuckets};
use css_ast::VisitNode;
use css_ast::visit::{NodeId, NodeVisitor, Visit, visitor};
use css_parse::{Arena, Tokens};
use smallvec::SmallVec;
use std::{collections::HashMap, mem};
use visit_flow::{VisitFlow, VisitFlowExt};

/// Sibling position data, computed lazily only when needed.
#[derive(Clone, Copy, Default)]
pub(crate) struct SiblingData {
	/// 1-based position among siblings.
	pub sibling_index: i32,
	/// Total number of siblings (including self).
	pub total_siblings: usize,
	/// Number of same-type siblings to the left.
	pub type_left: usize,
	/// Number of same-type siblings to the right.
	pub type_right: usize,
}

/// A node in the collected tree.
pub(crate) struct TreeNode<'a> {
	/// Gives the span and key of the node, which only a match needs.
	pub node: VisitNode<'a>,
	/// What matching reads from the node.
	pub data: NodeData,
	/// Index of parent node in the nodes array, None for root.
	pub parent_idx: Option<usize>,
	/// Sibling position data (computed lazily).
	pub sibling: SiblingData,
	/// Whether this node or any ancestor is a StyleRule.
	pub is_nested: bool,
	/// Indices of child nodes (only populated for nodes that could be ancestors).
	pub children: SmallVec<usize, 4, &'a Arena>,
}

/// Collector visitor for building the node tree.
pub(crate) struct NodeCollector<'x, 'a, 'b, 'arena> {
	/// All collected nodes.
	nodes: Vec<TreeNode<'arena>>,
	/// Stack of (node_index, children_nested) for tracking parent during traversal.
	stack: Vec<(usize, bool)>,
	/// Bucketed selectors, consulted to skip subtrees that can't contain any match.
	buckets: &'x SelectorBuckets<'a, 'b>,
	allocator: &'arena Arena,
	tokens: &'a Tokens<'a>,
}

impl<'x, 'a, 'b, 'arena> NodeCollector<'x, 'a, 'b, 'arena> {
	pub fn new(buckets: &'x SelectorBuckets<'a, 'b>, allocator: &'arena Arena, tokens: &'a Tokens<'a>) -> Self {
		Self { nodes: Vec::new(), stack: Vec::new(), buckets, allocator, tokens }
	}

	pub fn finalize(mut self, needs_type_tracking: bool) -> Vec<TreeNode<'arena>> {
		let mut roots = SmallVec::<_, 4, _>::new_in(self.allocator);
		roots.extend(self.nodes.iter().enumerate().filter(|(_, n)| n.parent_idx.is_none()).map(|(i, _)| i));

		self.compute_sibling_info(&roots, needs_type_tracking);

		for idx in 0..self.nodes.len() {
			if !self.nodes[idx].children.is_empty() {
				let children = mem::replace(&mut self.nodes[idx].children, SmallVec::new_in(self.allocator));
				self.compute_sibling_info(&children, needs_type_tracking);
				self.nodes[idx].children = children;
			}
		}

		self.nodes
	}

	fn compute_sibling_info(&mut self, children: &[usize], needs_type_tracking: bool) {
		let total = children.len();
		if total == 0 {
			return;
		}

		for (i, &child_idx) in children.iter().enumerate() {
			self.nodes[child_idx].sibling.sibling_index = (i + 1) as i32;
			self.nodes[child_idx].sibling.total_siblings = total;
		}

		if needs_type_tracking {
			let mut type_positions: HashMap<NodeId, Vec<usize>> = HashMap::new();

			// Two pass iteraiton to gather sibling counts
			for (i, &child_idx) in children.iter().enumerate() {
				let node_id = self.nodes[child_idx].data.node_id;
				type_positions.entry(node_id).or_default().push(i);
			}

			for (_node_id, positions) in type_positions {
				for (idx_in_type, &pos) in positions.iter().enumerate() {
					let child_idx = children[pos];
					self.nodes[child_idx].sibling.type_left = idx_in_type;
					self.nodes[child_idx].sibling.type_right = positions.len() - idx_in_type - 1;
				}
			}
		}
	}
}

#[visitor]
impl<'x, 'a, 'b, 'arena> Visit<'arena> for NodeCollector<'x, 'a, 'b, 'arena> {
	fn consider_node(&self, node: VisitNode) -> VisitFlow {
		// Only prune queryable nodes (which carry aggregated subtree metadata).
		// Transparent nodes use VisitNode::new_transparent with empty metadata,
		// so we can't make any pruning decision from it.
		if node.node_id.is_some() && !self.buckets.subtree_can_match(&node.subtree_metadata()) {
			return VisitFlow::SKIP_CHILDREN;
		}
		VisitFlow::DESCEND
	}

	fn enter_node(&mut self, query: VisitNode<'arena>) {
		let node_id = query.node_id.expect("NodeCollector only visits queryable nodes");

		let (parent_idx, parent_children_nested) =
			self.stack.last().map(|&(idx, nested)| (Some(idx), nested)).unwrap_or((None, false));

		let node_data = NodeData::from_query(query, self.tokens);
		let node_idx = self.nodes.len();
		let is_nested = parent_children_nested;

		self.nodes.push(TreeNode {
			node: query,
			data: node_data,
			parent_idx,
			sibling: SiblingData::default(),
			is_nested,
			children: SmallVec::new_in(self.allocator),
		});

		if let Some(parent_idx) = parent_idx {
			self.nodes[parent_idx].children.push(node_idx);
		}

		let is_style_rule = node_id == NodeId::StyleRule;
		let children_nested = is_nested || is_style_rule;
		self.stack.push((node_idx, children_nested));
	}

	fn exit_node(&mut self, _query: VisitNode) {
		self.stack.pop();
	}
}
