use crate::{
	css_feature::segment,
	data::{ID_NODES, MAX_ID_DEPTH},
};
use core::{
	cmp::Ordering,
	fmt::{self, Write},
};

/// The parent of a top-level segment such as `css`.
pub(crate) const NO_PARENT: u16 = u16::MAX;

pub(crate) struct IdNode {
	pub(crate) parent: u16,
	pub(crate) segment: u16,
}

/// A web-features compat key such as `css.properties.display`.
///
/// It displays and compares as the dotted key:
///
/// ```rust
/// use css_feature_data::CSSFeature;
/// let id = CSSFeature::by_property_name("display").unwrap().id();
/// assert_eq!(id, "css.properties.display");
/// assert_eq!(id.to_string(), "css.properties.display");
/// assert_eq!(id.segments().collect::<Vec<_>>(), ["css", "properties", "display"]);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct FeatureId(pub(crate) u16);

impl FeatureId {
	/// The `.`-separated segments of the key, outermost first.
	pub fn segments(self) -> impl Iterator<Item = &'static str> {
		let mut path = [0u16; MAX_ID_DEPTH];
		let mut depth = 0;
		let mut node = self.0;
		while node != NO_PARENT {
			path[depth] = node;
			depth += 1;
			node = ID_NODES[usize::from(node)].parent;
		}
		path.into_iter().take(depth).rev().map(|node| segment(ID_NODES[usize::from(node)].segment))
	}

	fn bytes(self) -> impl Iterator<Item = u8> {
		self.segments()
			.enumerate()
			.flat_map(|(index, segment)| (index > 0).then_some(b'.').into_iter().chain(segment.bytes()))
	}

	/// Orders the key against `key` as their strings would order.
	pub(crate) fn cmp_str(self, key: &str) -> Ordering {
		self.bytes().cmp(key.bytes())
	}
}

impl fmt::Display for FeatureId {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		for (index, segment) in self.segments().enumerate() {
			if index > 0 {
				f.write_char('.')?;
			}
			f.write_str(segment)?;
		}
		Ok(())
	}
}

impl fmt::Debug for FeatureId {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "\"{self}\"")
	}
}

impl PartialEq<str> for FeatureId {
	fn eq(&self, other: &str) -> bool {
		self.cmp_str(other).is_eq()
	}
}

impl PartialEq<&str> for FeatureId {
	fn eq(&self, other: &&str) -> bool {
		self == *other
	}
}
