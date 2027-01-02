use atom_set::{AtomSet, DynAtomSet};
use css_lexer::{Cursor, KindSet, Lexer};
use css_parse::{
	Arena, CursorCompactWriteSink, CursorToSourceCursorSink, NodeMetadata, NodeWithMetadata, Parse, Parser,
	ParserReturn, SourceCursor, SourceCursorSink, SourceOffset, ToCursors, Tokens,
};
use std::{
	cell::{Cell, Ref, RefCell},
	fmt::Write,
	marker::PhantomData,
	ops::Deref,
};

struct LenCounter(usize);

impl Write for LenCounter {
	fn write_str(&mut self, str: &str) -> std::fmt::Result {
		self.0 += str.len();
		Ok(())
	}
}

impl<'t> SourceCursorSink<'t> for LenCounter {
	fn append(&mut self, cursor: SourceCursor<'t>) {
		cursor.write_to(self).expect("LenCounter never errors");
	}
}

pub trait TransformerFeatures<M, N>: Sized + Default + Copy {
	fn transforms<'a, 'ctx>(self, transformer: &'ctx Transformer<'a, M, N, Self>, node: &mut N)
	where
		M: NodeMetadata,
		N: NodeWithMetadata<M> + css_ast::VisitableMut<'a>;
}

/// The text of a transformed tree, from [Transformer::text].
pub enum TransformedText<'t, 'a> {
	/// No node has been parsed into the tree, so it reads only from the source.
	Source(&'a str),
	/// The source followed by the text of every parsed node.
	Buffer(Ref<'t, css_parse::String<'a>>),
}

impl Deref for TransformedText<'_, '_> {
	type Target = str;

	fn deref(&self) -> &str {
		match self {
			Self::Source(text) => text,
			Self::Buffer(buffer) => buffer,
		}
	}
}

pub struct Transformer<'a, M: NodeMetadata, N: NodeWithMetadata<M>, F: TransformerFeatures<M, N>> {
	alloc: &'a Arena,
	atoms: &'static dyn DynAtomSet,
	changed: Cell<bool>,
	pub(crate) trivia: &'a [css_parse::TriviaRun],
	/// The source text followed by the text of every node parsed by [Transformer::parse]; empty until the first parse.
	text: RefCell<css_parse::String<'a>>,
	/// The tokens of the source text and of every node parsed by [Transformer::parse].
	tokens: RefCell<Tokens<'a>>,
	source_text: &'a str,
	_phantom: PhantomData<(M, N, F)>,
}

impl<'a, M: NodeMetadata, N: NodeWithMetadata<M>, F: TransformerFeatures<M, N>> Transformer<'a, M, N, F> {
	/// Rewrites a parse result in place and returns whether the tree changed.
	pub fn transform(
		alloc: &'a Arena,
		features: F,
		atoms: &'static dyn DynAtomSet,
		parsed: &mut ParserReturn<'a, N>,
	) -> bool
	where
		N: css_ast::VisitableMut<'a> + ToCursors,
	{
		let trivia = parsed.trivia_runs();
		parsed
			.edit(|node, source_text, tokens| {
				let transformer = Self {
					alloc,
					atoms,
					trivia,
					changed: Cell::new(false),
					text: RefCell::new(css_parse::String::new_in(alloc)),
					tokens: RefCell::new(std::mem::replace(tokens, Tokens::empty(alloc))),
					source_text,
					_phantom: PhantomData,
				};
				features.transforms(&transformer, node);
				*tokens = transformer.tokens.into_inner();
				let buffer = transformer.text.into_inner();
				let changed = transformer.changed.get();
				(changed, (changed && !buffer.is_empty()).then(|| buffer.into_str()))
			})
			.unwrap_or(false)
	}

	/// Records that a transform changed the tree without minting tokens, for example by removing a node.
	pub fn mark_changed(&self) {
		self.changed.set(true);
	}

	/// Puts `new` in place of `node`, recording that the tree changed.
	pub fn replace<T>(&self, node: &mut T, new: T) {
		*node = new;
		self.changed.set(true);
	}

	pub fn alloc(&self) -> &'a Arena {
		self.alloc
	}

	/// Returns the text every cursor in the transformed tree reads from: the source, followed by the text of every
	/// parsed node. Drop it before calling [Transformer::parse].
	pub fn text(&self) -> TransformedText<'_, 'a> {
		let buffer = self.text.borrow();
		if buffer.is_empty() { TransformedText::Source(self.source_text) } else { TransformedText::Buffer(buffer) }
	}

	/// Returns the table holding every token in the transformed tree: those of the source, followed by those of every
	/// parsed node. Drop it before calling [Transformer::parse].
	pub fn tokens(&self) -> Ref<'_, Tokens<'a>> {
		self.tokens.borrow()
	}

	/// Moves the table out, leaving an empty one, so that it can go back to the parsed tree once every transform has
	/// run. [Transformer::text] stays available for writing that tree. [Transformer::parse] must not be called
	/// afterwards, as new tokens would take the ids of the source's.
	pub fn take_tokens(&self) -> Tokens<'a> {
		self.tokens.replace(Tokens::empty(self.alloc))
	}

	/// Pairs `cursor` with its text. Text of a parsed node's token is copied into the arena, as
	/// [Transformer::text] may grow.
	pub fn to_source_cursor(&self, cursor: Cursor) -> SourceCursor<'a> {
		if (cursor.offset().0 as usize) < self.source_text.len() {
			return SourceCursor::from(cursor, cursor.str_slice(self.source_text));
		}
		let text = css_parse::String::from_str_in(cursor.str_slice(&self.text()), self.alloc).into_str();
		SourceCursor::from(cursor, text)
	}

	/// Checks a single numeric token against a unit conversion without rounding through f32.
	pub(crate) fn eq_scaled_number(
		&self,
		node: &impl ToCursors,
		numerator: u32,
		denominator: u32,
		number: &str,
	) -> bool {
		#[derive(Default)]
		struct SingleToken<'s> {
			cursor: Option<SourceCursor<'s>>,
			multiple: bool,
		}

		impl<'s> SourceCursorSink<'s> for SingleToken<'s> {
			fn append(&mut self, cursor: SourceCursor<'s>) {
				self.multiple = self.cursor.replace(cursor).is_some();
			}
		}

		let tokens = self.tokens();
		let text = self.text();
		let mut token = SingleToken::default();
		node.to_cursors(&mut CursorToSourceCursorSink::new(&tokens, &text, &mut token));
		!token.multiple && token.cursor.is_some_and(|cursor| cursor.eq_scaled_number(numerator, denominator, number))
	}

	/// Returns the length of `node` once written by [CursorCompactWriteSink].
	pub fn compacted_len(&self, node: &impl ToCursors) -> usize {
		let tokens = self.tokens();
		let text = self.text();
		let mut counter = LenCounter(0);
		let writer = CursorCompactWriteSink::new(&mut counter);
		node.to_cursors(&mut CursorToSourceCursorSink::new(&tokens, &text, writer));
		counter.0
	}

	/// Returns `text`, which must be a single token, in its compacted form, or `None` if it is not exactly one token.
	pub fn compact(&self, text: &'a str) -> Option<&'a str> {
		let token = Lexer::new(self.atoms, text).advance();
		if token.len() as usize != text.len() {
			return None;
		}
		let cursor = SourceCursor::from(Cursor::new(SourceOffset(0), token), text);
		if !cursor.may_compact() {
			return Some(text);
		}
		let mut compacted = css_parse::String::new_in(self.alloc);
		cursor.compact().write_to(&mut compacted).ok()?;
		Some(compacted.into_str())
	}

	/// Parses `text` as a `T` to put into the tree, returning `None` if `text` does not parse entirely.
	///
	/// The new node's tokens take offsets past the end of everything parsed so far, and `text` is appended to
	/// [Transformer::text] so those offsets resolve to it. The tokens are added to [Transformer::tokens].
	pub fn parse<T: Parse<'a> + ToCursors>(&self, text: &'a str) -> Option<T> {
		let base = SourceOffset(self.text().len() as u32);
		let tokens = self.take_tokens();
		let added_len = tokens.added_len();
		let parsed = Parser::with_tokens(self.alloc, tokens, text, base, Lexer::new_at(self.atoms, text, base))
			.parse_entirely::<T>();
		let output = parsed.output.filter(|_| parsed.errors.is_empty());
		let mut tokens = parsed.tokens;
		if output.is_none() {
			tokens.truncate_added(added_len);
		}
		*self.tokens.borrow_mut() = tokens;
		let output = output?;
		let mut buffer = self.text.borrow_mut();
		if buffer.is_empty() {
			buffer.push_str(self.source_text);
		}
		buffer.push_str(text);
		Some(output)
	}

	pub fn to_atom<A: AtomSet + PartialEq>(&self, c: Cursor) -> A {
		let bits = c.token().atom_bits();
		if bits == 0 {
			if c != KindSet::ATOM_LIKE {
				return A::from_bits(0);
			}
			return A::from_str(&self.to_source_cursor(c).parse(self.alloc));
		}
		A::from_bits(bits)
	}
}

#[macro_export]
macro_rules! transformer {
	($(#[$meta:meta])* $vis:vis enum $feature: ident [ $metadata: ident ] { $( $(#[$varmeta:meta])* $variant: ident$(,)?)+ } ) => {
			use $crate::Transform;

			$(#[$meta])*
			#[bitmask(u16)]
			pub enum $feature {
				$(
					$(#[$varmeta])*
					$variant,
				)+
			}

			impl<N> $crate::TransformerFeatures<$metadata, N> for $feature
			where
				N: ::css_parse::NodeWithMetadata<$metadata>
			{
				fn transforms<'a, 'ctx>(self, transformer: &'ctx $crate::Transformer<'a, $metadata, N, Self>, node: &mut N)
				where
					N: ::css_ast::VisitableMut<'a>,
				{
					enum Pass<'a, 'ctx, N: ::css_parse::NodeWithMetadata<$metadata>> {
						$($variant($variant<'a, 'ctx, N>),)+
					}
					::css_ast::forward_visit_mut!(
						[<'a, 'ctx, N: ::css_parse::NodeWithMetadata<$metadata>>] Pass<'a, 'ctx, N> { $($variant),+ }
					);

					let metadata = ::css_parse::NodeWithMetadata::metadata(node);
					let mut passes = ::css_parse::Vec::new_in(transformer.alloc());
					$(
						if self.contains(Self::$variant)
							&& !<$variant<'a, 'ctx, N> as $crate::Transform<'a, 'ctx, $metadata, N, Self>>::skips_subtree(&metadata) {
							passes.push(Pass::$variant($variant::new(transformer)));
						}
					)+
					if !passes.is_empty() {
						let _ = ::css_ast::VisitableMut::accept_mut(node, &mut ::css_ast::FusedVisitor::new_in(transformer.alloc(), passes));
					}
				}
			}
    };
	}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::CssMinifierFeature;
	use css_ast::{CssAtomSet, StyleSheet};

	#[test]
	fn retransforming_keeps_the_text_of_earlier_replacements() {
		let alloc = Arena::default();
		let source = "a { width: 0px; color: #ff0000 }";
		let mut parsed = Parser::new(&alloc, source, Lexer::new(&CssAtomSet::ATOMS, source))
			.parse_entirely::<StyleSheet>()
			.with_trivia();
		assert!(Transformer::transform(&alloc, CssMinifierFeature::ReduceLengths, &CssAtomSet::ATOMS, &mut parsed));
		assert!(Transformer::transform(&alloc, CssMinifierFeature::ReduceColors, &CssAtomSet::ATOMS, &mut parsed));
		assert!(!Transformer::transform(&alloc, CssMinifierFeature::none(), &CssAtomSet::ATOMS, &mut parsed));
		assert_eq!(parsed.source_text, source);
		let mut output = String::new();
		parsed.to_source_cursors(&mut CursorCompactWriteSink::new(&mut output));
		assert_eq!(output, "a{width:0;color:red}");
	}

	#[test]
	fn failed_parse_has_no_transformed_output() {
		let alloc = Arena::default();
		let source = ")";
		let mut parsed =
			Parser::new(&alloc, source, Lexer::new(&CssAtomSet::ATOMS, source)).parse_entirely::<css_ast::Length>();
		assert!(!Transformer::transform(&alloc, CssMinifierFeature::ReduceLengths, &CssAtomSet::ATOMS, &mut parsed));
		assert!(!parsed.errors.is_empty());
		let mut output = String::new();
		parsed.to_source_cursors(&mut CursorCompactWriteSink::new(&mut output));
		assert_eq!(output, "");
	}
}
