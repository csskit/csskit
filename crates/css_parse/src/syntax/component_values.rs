use super::prelude::*;
use crate::{AssociatedWhitespaceRules, State};

use super::ComponentValue;

/// <https://drafts.csswg.org/css-syntax-3/#consume-list-of-components>
#[node]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde())]
pub struct ComponentValues<'a> {
	pub values: Vec<'a, ComponentValue<'a>>,
}

impl<'a> Peek<'a> for ComponentValues<'a> {
	const PEEK_KINDSET: KindSet = ComponentValue::PEEK_KINDSET;
}

impl<'a> ParseInfallible<'a> for ComponentValues<'a> {
	// https://drafts.csswg.org/css-syntax-3/#consume-list-of-components
	fn parse_infallible<Iter>(p: &mut Parser<'a, Iter>) -> Self
	where
		Iter: Iterator<Item = Cursor> + Clone,
	{
		let state = p.state;
		let nested = state.contains(State::NestedComponentValues);
		p.state = state | State::NestedComponentValues;
		let mut values = Vec::new_in(p.alloc());
		let mut last_was_whitespace = false;
		let mut whitespace_after_colon = false;
		let mut trailing_whitespace = None;

		loop {
			if p.at_end() {
				break;
			}
			if p.next_is_stop() {
				break;
			}
			if let Some(mut value) =
				p.parse_if_peek::<ComponentValue>().expect("ComponentValue parses every kind it peeks")
			{
				if let ComponentValue::Delim(d) = value
					&& last_was_whitespace
					&& d.associated_whitespace().contains(AssociatedWhitespaceRules::EnforceAfter)
				{
					let rules = d.associated_whitespace() | AssociatedWhitespaceRules::EnforceBefore;
					value = ComponentValue::Delim(d.with_associated_whitespace(rules))
				}
				// Whitespace at either edge of the list separates nothing - CSS discards it when consuming a
				// declaration value or an at-rule prelude - so it is trivia and a minifier can remove it.
				// Whitespace between two values is grammar (`foo(.a .b)` is not `foo(.a.b)`) and stays significant.
				last_was_whitespace = match value {
					ComponentValue::Whitespace(ws) => {
						whitespace_after_colon |= matches!(values.last(), Some(ComponentValue::Colon(_)));
						if values.iter().all(|value| matches!(value, ComponentValue::Whitespace(_))) {
							value = ComponentValue::Whitespace(ws.with_significant_whitespace(false));
						} else if trailing_whitespace.is_none() {
							trailing_whitespace = Some(values.len());
						}
						true
					}
					_ => {
						trailing_whitespace = None;
						false
					}
				};
				values.push(value);
			} else {
				break;
			}
		}

		whitespace_after_colon |= p.state.contains(State::WhitespaceAfterColon);
		p.state = state;
		if nested {
			if whitespace_after_colon {
				p.state = state | State::WhitespaceAfterColon;
			}
		} else if whitespace_after_colon && p.peek_n(1) != Kind::LeftCurly {
			Self::trivialise_whitespace_after_colons(&mut values);
		}

		if let Some(index) = trailing_whitespace {
			for value in &mut values[index..] {
				if let ComponentValue::Whitespace(ws) = value {
					*value = ComponentValue::Whitespace(ws.with_significant_whitespace(false));
				}
			}
		}
		Self { values }
	}
}

impl<'a> ComponentValues<'a> {
	fn trivialise_whitespace_after_colons(values: &mut [ComponentValue<'a>]) {
		let end = values
			.iter()
			.rposition(
				|value| matches!(value, ComponentValue::SimpleBlock(block) if Cursor::from(block.open) == Kind::LeftCurly),
			)
			.unwrap_or(0);
		let mut after_colon = false;
		for value in &mut values[end..] {
			match value {
				ComponentValue::Colon(_) => after_colon = true,
				ComponentValue::Whitespace(ws) if after_colon => {
					*value = ComponentValue::Whitespace(ws.with_significant_whitespace(false));
				}
				ComponentValue::Function(function) => {
					Self::trivialise_whitespace_after_colons(&mut function.params.values);
					after_colon = false;
				}
				ComponentValue::SimpleBlock(block) => {
					Self::trivialise_whitespace_after_colons(&mut block.values.values);
					after_colon = false;
				}
				_ => after_colon = false,
			}
		}
	}
}

impl<'a, M: NodeMetadata> NodeWithMetadata<M> for ComponentValues<'a> {
	fn metadata(&self) -> M {
		M::default()
	}
}

impl<'a> DeclarationValue<'a, ()> for ComponentValues<'a> {
	fn parse_custom_declaration_value<Iter>(p: &mut Parser<'a, Iter>, _name: Cursor) -> Result<Self>
	where
		Iter: Iterator<Item = crate::Cursor> + Clone,
	{
		Self::parse(p)
	}

	fn is_computed_declaration_value<Iter>(p: &Parser<'a, Iter>, c: Cursor) -> bool
	where
		Iter: Iterator<Item = crate::Cursor> + Clone,
	{
		<Self as Peek>::peek(p, c)
	}

	fn parse_computed_declaration_value<Iter>(p: &mut Parser<'a, Iter>, _name: Cursor) -> Result<Self>
	where
		Iter: Iterator<Item = crate::Cursor> + Clone,
	{
		Self::parse(p)
	}

	fn parse_unknown_declaration_value<Iter>(p: &mut Parser<'a, Iter>, _name: Cursor) -> Result<Self>
	where
		Iter: Iterator<Item = crate::Cursor> + Clone,
	{
		Self::parse(p)
	}
}

impl<'a> ToCursors for ComponentValues<'a> {
	fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
		ToCursors::to_cursors(&self.values, s)
	}
}

impl<'a> ToSpan for ComponentValues<'a> {
	fn to_span(&self) -> Span {
		self.values.to_span()
	}
}

// Implement for ComponentValues - compare sequences, ignoring whitespace
impl<'a> SemanticEq for ComponentValues<'a> {
	fn semantic_eq(&self, other: &Self, source_text: &str) -> bool {
		self.values.semantic_eq(&other.values, source_text)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{EmptyAtomSet, test_helpers::*};

	#[test]
	fn test_writes() {
		assert_parse!(EmptyAtomSet::ATOMS, ComponentValues, "body{color:black}");
		assert_parse!(EmptyAtomSet::ATOMS, ComponentValues, "body");
	}

	#[test]
	fn test_writes_with_trivia() {
		assert_parse!(EmptyAtomSet::ATOMS, ComponentValues, "/*comment*/foo");
		assert_parse!(EmptyAtomSet::ATOMS, ComponentValues, " /*comment*/ foo");
		assert_parse!(EmptyAtomSet::ATOMS, ComponentValues, "/*a*/foo/*b*/bar");
		assert_parse!(EmptyAtomSet::ATOMS, ComponentValues, "foo/*comment*/bar");
		assert_parse!(EmptyAtomSet::ATOMS, ComponentValues, " \t foo");
		assert_parse!(EmptyAtomSet::ATOMS, ComponentValues, " /*start*/ foo /*mid*/ bar");
		assert_parse!(EmptyAtomSet::ATOMS, ComponentValues, "/*comment*/foo");
	}

	#[test]
	fn test_edge_whitespace_split_by_comment_is_trivia() {
		for source_text in [" /**/ foo", "foo /**/ ", " /**/ "] {
			let alloc = crate::Arena::default();
			let lexer = css_lexer::Lexer::new(&EmptyAtomSet::ATOMS, source_text);
			let mut parser = crate::Parser::new(&alloc, source_text, lexer);
			let values = parser.parse_entirely::<ComponentValues>().output.unwrap().values;
			for value in values.iter() {
				if let ComponentValue::Whitespace(ws) = value {
					let cursor: Cursor = (*ws).into();
					assert!(!cursor.token().whitespace_is_significant(), "{source_text:?}: {values:?}");
				}
			}
		}
	}
}
