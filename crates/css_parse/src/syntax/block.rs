use super::prelude::*;
use crate::{
	BadDeclaration, Declaration, DeclarationGroup, DeclarationOrBad, RuleVariants, SourceOffset, TokenId, token_macros,
};

pub(crate) const STRAY_KINDS: KindSet =
	KindSet::new(&[Kind::CdcOrCdo, Kind::RightParen, Kind::RightSquare, Kind::BadString, Kind::BadUrl]);

/// This trait provides an implementation for ["consuming a blocks contents"][1].
///
/// ```md
/// <block>
///
///  │├─ "{" ─╭──╮─╭─ <ws-*> ─╮─╭─╮─╭─ ";" ─╮─╭─╮─ <R> ─╭─╮─ "}" ─┤│
///           │  │ ╰──────────╯ │ │ ╰───────╯ │ ├─ <D> ─┤ │
///           │  ╰──────────────╯ ╰───────────╯ ╰───────╯ │
///           ╰───────────────────────────────────────────╯
/// ```
///
/// [1]: https://drafts.csswg.org/css-syntax-3/#consume-block-contents
#[node]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "serde", serde(bound(serialize = "D: serde::Serialize, R: serde::Serialize")))]
pub struct Block<'a, D, R, M>
where
	D: DeclarationValue<'a, M>,
	M: NodeMetadata,
{
	pub open_curly: token_macros::LeftCurly,
	pub declarations: Vec<'a, Declaration<'a, D, M>>,
	pub rules: Vec<'a, R>,
	pub close_curly: token_macros::RightCurly,
	#[cfg_attr(feature = "serde", serde(skip))]
	pub meta: M,
}

impl<'a, D, R, M> NodeWithMetadata<M> for Block<'a, D, R, M>
where
	D: DeclarationValue<'a, M>,
	M: NodeMetadata,
{
	fn metadata(&self) -> M {
		self.meta
	}
}

impl<'a, D, R, M> Peek<'a> for Block<'a, D, R, M>
where
	D: DeclarationValue<'a, M>,
	M: NodeMetadata,
{
	const PEEK_KINDSET: KindSet = KindSet::new(&[Kind::LeftCurly]);
}

/// The contents of a [Block] without its braces, such as the value of an HTML `style` attribute. It is an
/// implementation of ["parse a block's contents"][1], and runs to the end of the input.
///
/// [1]: https://drafts.csswg.org/css-syntax-3/#parse-block-contents
#[node]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "serde", serde(bound(serialize = "D: serde::Serialize, R: serde::Serialize")))]
pub struct BlockContents<'a, D, R, M>
where
	D: DeclarationValue<'a, M>,
	M: NodeMetadata,
{
	pub declarations: Vec<'a, Declaration<'a, D, M>>,
	pub rules: Vec<'a, R>,
	#[cfg_attr(feature = "serde", serde(skip))]
	pub meta: M,
}

impl<'a, D, R, M> NodeWithMetadata<M> for BlockContents<'a, D, R, M>
where
	D: DeclarationValue<'a, M>,
	M: NodeMetadata,
{
	fn metadata(&self) -> M {
		self.meta
	}
}

impl<'a, D, R, M> Parse<'a> for BlockContents<'a, D, R, M>
where
	D: DeclarationValue<'a, M>,
	R: Parse<'a> + NodeWithMetadata<M> + RuleVariants<'a, DeclarationValue = D, Metadata = M>,
	M: NodeMetadata,
{
	fn parse(p: &mut Parser<'a>) -> Result<Self> {
		Self::parse_contents(p, false)
	}
}

impl<'a, D, R, M> Parse<'a> for Block<'a, D, R, M>
where
	D: DeclarationValue<'a, M>,
	R: Parse<'a> + NodeWithMetadata<M> + RuleVariants<'a, DeclarationValue = D, Metadata = M>,
	M: NodeMetadata,
{
	fn parse(p: &mut Parser<'a>) -> Result<Self> {
		let open_curly = p.parse::<T!['{']>()?;
		let BlockContents { declarations, rules, meta } = BlockContents::parse_contents(p, true)?;
		let close_curly = p.parse_if_peek::<T!['}']>()?.unwrap_or_else(|| <T!['}']>::missing(p));
		Ok(Self { open_curly, declarations, rules, close_curly, meta })
	}
}

impl<'a, D, R, M> BlockContents<'a, D, R, M>
where
	D: DeclarationValue<'a, M>,
	R: Parse<'a> + NodeWithMetadata<M> + RuleVariants<'a, DeclarationValue = D, Metadata = M>,
	M: NodeMetadata,
{
	fn parse_contents(p: &mut Parser<'a>, in_braces: bool) -> Result<Self> {
		let nested = p.is(State::Nested);
		let mut declarations = Vec::new_in(p.alloc());
		let mut rules = Vec::new_in(p.alloc());
		let mut meta = if nested { M::default().with_nested() } else { M::default() };

		// Per CSS Syntax spec: maintain a buffer of declarations to flush when we encounter rules.
		// This enables proper interleaving of declarations and rules.
		let mut decls: Vec<'a, DeclarationOrBad<'a, D, M>> = Vec::new_in(p.alloc());
		let groups = R::from_declaration_group(DeclarationGroup { declarations: Vec::new_in(p.alloc()) }).is_some();

		// Flush the decls buffer into the rules list as a DeclarationGroup.
		// Per spec: "If decls is not empty, append it to rules, and set decls to a fresh empty list"
		macro_rules! flush_decls {
			() => {
				if !decls.is_empty() {
					let group =
						DeclarationGroup { declarations: std::mem::replace(&mut decls, Vec::new_in(p.alloc())) };
					if let Some(rule) = R::from_declaration_group(group) {
						meta = meta.merge(rule.metadata());
						rules.push(rule);
					}
				}
			};
		}

		macro_rules! push_bad {
			($bad:expr, $cursor:expr) => {
				let bad = $bad;
				if groups {
					p.diagnose(Diagnostic::new($cursor, Diagnostic::unexpected));
					decls.push(DeclarationOrBad::Bad(bad));
				} else if let Some(rule) = R::bad_declaration(crate::Box::new_in(p.alloc(), bad)) {
					p.diagnose(Diagnostic::new($cursor, Diagnostic::unexpected));
					rules.push(rule);
				}
			};
		}

		loop {
			// While by default the parser will skip whitespace, the Declaration or Rule type may be a whitespace sensitive
			// node, for example `ComponentValues`. As such whitespace needs to be consumed here, before Declarations and
			// Rules are parsed.
			// Additional tokens, such as CDC (`-->`) and CDO (`<!--`), Semicolon, RightParen, RightSquare are not valid
			// component values and are not consumed by the declaration/rule/bad-declaration recovery paths below. Left
			// unconsumed they cause a zero-progress loop and unbounded allocation. Per CSS Syntax they are only meaningful
			// at the stylesheet top level, so discard them here, mirroring the stylesheet top-level loop.
			if p.peek_n(1) == Kind::Semicolon {
				let old_skip = p.set_skip(KindSet::TRIVIA.add(Kind::Semicolon));
				p.consume_trivia_as_leading();
				p.set_skip(old_skip);
				continue;
			}
			p.consume_trivia_as_leading();
			let stray_kinds = if in_braces { STRAY_KINDS } else { STRAY_KINDS.add(Kind::RightCurly) };
			let c = p.peek_n(1);
			if c == stray_kinds {
				let checkpoint = p.checkpoint();
				let bad = BadDeclaration::parse_stray(p)?;
				if groups {
					decls.push(DeclarationOrBad::Bad(bad));
					continue;
				}
				if let Some(rule) = R::bad_declaration(crate::Box::new_in(p.alloc(), bad)) {
					rules.push(rule);
					continue;
				}
				p.rewind(checkpoint);
				let old_skip = p.set_skip(stray_kinds);
				p.consume_trivia_as_leading();
				p.set_skip(old_skip);
				continue;
			}
			if p.at_end() {
				break;
			}
			let c = p.peek_n(1);
			if <T!['}']>::peek(p, c) {
				break;
			}
			let old_state = p.set_state(State::Nested);
			let checkpoint = p.checkpoint();
			if <T![AtKeyword]>::peek(p, c) {
				let rule = p.parse::<R>();
				p.set_state(old_state);
				match rule {
					Ok(rule) => {
						flush_decls!();
						meta = meta.merge(rule.metadata());
						rules.push(rule);
					}
					// An at-rule that cannot be parsed, even as an unknown at-rule, is not an error for the block that
					// contains it. Consume it as a bad declaration to avoid propagating it.
					Err(_) => {
						p.rewind(checkpoint);
						p.set_state(State::Nested);
						let bad_decl = p.parse::<BadDeclaration>();
						p.set_state(old_state);
						if let Ok(bad_decl) = bad_decl {
							push_bad!(bad_decl, c);
						}
					}
				}
			} else if <Declaration<'a, D, M>>::peek(p, c)
				&& let Ok(mut decl) = p.parse::<Declaration<'a, D, M>>().inspect_err(|_| p.rewind(checkpoint.clone()))
			{
				// https://drafts.csswg.org/css-syntax-3/#consume-a-blocks-contents
				// Parsing a declaration can result in an error, at which point the parser must be rewound and a Rule parse
				// must be attempted. The CSS spec allows parsers to discard unknown rules as syntax errors, but this parser
				// needs to retain them as unknown declarations, which creates some ambiguity as a Declaration may successfully
				// parse as an unknown. In these cases attempting to parse as a Rule should also be tried so that valid Rules
				// are not accidentally parsed as Unknown Declarations.
				//
				// Only reparse as a rule if:
				// 1. The declaration is unknown (not recognized property/value)
				// 2. The declaration name is invalid (not a known CSS property name)
				// 3. Re-parsing as a rule succeeds AND produces a known rule (not UnknownQualifiedRule/UnknownAtRule)
				//
				// This ensures:
				// - `background: var(--bg);` stays as declaration (valid name, even if unknown value)
				// - `.foo {...}` becomes a rule (invalid declaration name, parses as known StyleRule)
				// - `bad-prop: value;` stays as declaration (both unknown, prefer declaration)
				if decl.is_unknown() && decl.semicolon.is_none() && !D::valid_declaration_name(p, p.cursor(decl.name)) {
					let value_ends_at_block = p.peek_n(1) == Kind::LeftCurly;
					p.rewind(checkpoint.clone());
					if let Ok(rule) = p.parse::<R>()
						&& (value_ends_at_block || !rule.is_unknown())
					{
						// Successfully parsed as a known rule, use it instead of the unknown declaration
						flush_decls!();
						p.set_state(old_state);
						meta = meta.merge(rule.metadata());
						rules.push(rule);
						continue;
					}
					// Failed to parse as rule or rule was also unknown, re-parse as declaration
					p.rewind(checkpoint);
					decl = p.parse::<Declaration<'a, D, M>>()?;
				}
				p.set_state(old_state);
				flush_decls!();
				meta = meta.merge(decl.metadata());
				declarations.push(decl);
			} else {
				// Not an at-rule, not a declaration - try parsing as a qualified rule
				let result = p.parse::<R>();
				p.set_state(old_state);
				match result {
					Ok(rule) => {
						flush_decls!();
						meta = meta.merge(rule.metadata());
						rules.push(rule);
					}
					Err(_) => {
						// Failed as both declaration and rule - consume as bad declaration for error recovery
						p.rewind(checkpoint);
						p.set_state(State::Nested);
						let bad_decl = p.parse::<BadDeclaration>();
						p.set_state(old_state);
						if let Ok(bad_decl) = bad_decl {
							push_bad!(bad_decl, c);
						}
					}
				}
			}
		}

		// Flush any remaining declarations to rules
		flush_decls!();
		Ok(Self { declarations, rules, meta })
	}
}

/// Passes on the cursors of a rule, after those of each declaration which starts before it.
struct RuleOrder<'d, 's, 'a, D: DeclarationValue<'a, M>, M: NodeMetadata, S: ?Sized> {
	declarations: &'d [Declaration<'a, D, M>],
	sink: &'s mut S,
	at_rule_start: bool,
}

impl<'a, D, M, S> RuleOrder<'_, '_, 'a, D, M, S>
where
	D: DeclarationValue<'a, M> + ToCursors,
	M: NodeMetadata,
	S: CursorSink + ?Sized,
{
	fn write_declarations_before(&mut self, offset: SourceOffset) {
		if !std::mem::take(&mut self.at_rule_start) {
			return;
		}
		while let Some((declaration, rest)) = self.declarations.split_first() {
			if self.sink.cursor(declaration.name.into()).offset() >= offset {
				break;
			}
			declaration.to_cursors(self.sink);
			self.declarations = rest;
		}
	}
}

impl<'a, D, M, S> CursorSink for RuleOrder<'_, '_, 'a, D, M, S>
where
	D: DeclarationValue<'a, M> + ToCursors,
	M: NodeMetadata,
	S: CursorSink + ?Sized,
{
	fn append(&mut self, cursor: Cursor) {
		self.write_declarations_before(cursor.offset());
		self.sink.append(cursor);
	}

	#[inline]
	fn cursor(&self, id: TokenId) -> Cursor {
		self.sink.cursor(id)
	}

	fn append_trivia(&mut self, cursor: Cursor) {
		self.write_declarations_before(cursor.offset());
		self.sink.append_trivia(cursor);
	}

	fn empty_at(&mut self, offset: SourceOffset) {
		self.write_declarations_before(offset);
		self.sink.empty_at(offset);
	}

	#[inline]
	fn skip_bounded(&self) -> bool {
		self.sink.skip_bounded()
	}
}

/// Writes `declarations` and `rules` in source order. Each is already in source order, but either may start first.
fn contents_to_cursors<'a, D, R, M>(
	declarations: &[Declaration<'a, D, M>],
	rules: &[R],
	sink: &mut (impl CursorSink + ?Sized),
) where
	D: DeclarationValue<'a, M> + ToCursors,
	R: ToCursors,
	M: NodeMetadata,
{
	let mut order = RuleOrder { declarations, sink, at_rule_start: false };
	for rule in rules {
		if order.declarations.is_empty() {
			rule.to_cursors(order.sink);
		} else {
			order.at_rule_start = true;
			rule.to_cursors(&mut order as &mut dyn CursorSink);
		}
	}
	for declaration in order.declarations {
		declaration.to_cursors(order.sink);
	}
}

impl<'a, D, R, M> ToCursors for Block<'a, D, R, M>
where
	D: DeclarationValue<'a, M> + ToCursors,
	R: ToCursors,
	M: NodeMetadata,
{
	fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
		ToCursors::to_cursors(&self.open_curly, s);
		if !s.skip_bounded() {
			contents_to_cursors(&self.declarations, &self.rules, s);
		}
		ToCursors::to_cursors(&self.close_curly, s);
	}

	#[inline]
	fn has_cursors(&self) -> bool {
		true
	}
}

impl<'a, D, R, M> SemanticEq for Block<'a, D, R, M>
where
	D: DeclarationValue<'a, M>,
	R: SemanticEq,
	M: NodeMetadata,
{
	fn semantic_eq(&self, other: &Self, tokens: &Tokens, source_text: &str) -> bool {
		self.open_curly.semantic_eq(&other.open_curly, tokens, source_text)
			&& self.close_curly.semantic_eq(&other.close_curly, tokens, source_text)
			&& self.declarations.semantic_eq(&other.declarations, tokens, source_text)
			&& self.rules.semantic_eq(&other.rules, tokens, source_text)
	}
}

impl<'a, D, R, M> ToCursors for BlockContents<'a, D, R, M>
where
	D: DeclarationValue<'a, M> + ToCursors,
	R: ToCursors,
	M: NodeMetadata,
{
	fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
		contents_to_cursors(&self.declarations, &self.rules, s);
	}
}

impl<'a, D, R, M> SemanticEq for BlockContents<'a, D, R, M>
where
	D: DeclarationValue<'a, M>,
	R: SemanticEq,
	M: NodeMetadata,
{
	fn semantic_eq(&self, other: &Self, tokens: &Tokens, source_text: &str) -> bool {
		self.declarations.semantic_eq(&other.declarations, tokens, source_text)
			&& self.rules.semantic_eq(&other.rules, tokens, source_text)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::EmptyAtomSet;
	use crate::{Cursor, test_helpers::*};

	#[derive(Debug)]
	struct Decl(T![Ident]);

	impl<M: NodeMetadata> NodeWithMetadata<M> for Decl {
		fn metadata(&self) -> M {
			M::default()
		}
	}

	impl<'a, M: NodeMetadata> DeclarationValue<'a, M> for Decl {
		fn parse_specified_declaration_value(p: &mut Parser<'a>, _: Cursor) -> Result<Self> {
			p.parse::<T![Ident]>().map(Self)
		}
	}

	impl ToCursors for Decl {
		fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
			ToCursors::to_cursors(&self.0, s);
		}
	}

	impl SemanticEq for Decl {
		fn semantic_eq(&self, other: &Self, tokens: &Tokens, source_text: &str) -> bool {
			self.0.semantic_eq(&other.0, tokens, source_text)
		}
	}

	impl NodeWithMetadata<()> for T![Ident] {
		fn metadata(&self) {}
	}

	#[derive(Debug)]
	struct Rule(T![Ident]);

	impl<'a> Parse<'a> for Rule {
		fn parse(p: &mut Parser<'a>) -> Result<Self> {
			Ok(Self(p.parse::<T![Ident]>()?))
		}
	}

	impl ToCursors for Rule {
		fn to_cursors(&self, s: &mut (impl CursorSink + ?Sized)) {
			ToCursors::to_cursors(&self.0, s);
		}
	}

	impl NodeWithMetadata<()> for Rule {
		fn metadata(&self) {}
	}

	impl<'a> crate::RuleVariants<'a> for Rule {
		type DeclarationValue = Decl;
		type Metadata = ();
	}

	#[test]
	fn test_writes() {
		assert_parse!(EmptyAtomSet::ATOMS, Block<Decl, Rule, ()>, "{color:black}");
	}

	#[test]
	fn test_missing_close_curly_recovers() {
		assert_parse_recovers!(EmptyAtomSet::ATOMS, Block<Decl, Rule, ()>, "{color:black", "{color:black}");
		assert_parse_recovers!(EmptyAtomSet::ATOMS, Block<Decl, Rule, ()>, "{color:black;", "{color:black;}");
	}

	#[test]
	fn test_bad_string_in_block_does_not_hang() {
		let alloc = crate::Arena::new();
		for src in
			[":{\".\n", "am:{\"\n", "alm:{\"\n", "alm:{\";.\n", "alm:{\"; }.\n", "alm:s {\n \x16\x00\x00:\";\n }\n"]
		{
			let lexer = css_lexer::Lexer::new(&EmptyAtomSet::ATOMS, src);
			let mut parser = crate::Parser::new(&alloc, src, lexer);
			let _ = parser.parse::<Block<Decl, Rule, ()>>();
		}
	}

	#[test]
	fn test_trailing_error_kinds_do_not_oom() {
		let alloc = crate::Arena::new();
		for src in ["{)))))))))))))", "{))))))))))))))", "{\r)))))))))))))"] {
			let lexer = css_lexer::Lexer::new(&EmptyAtomSet::ATOMS, src);
			let mut parser = crate::Parser::new(&alloc, src, lexer);
			let _ = parser.parse::<Block<Decl, Rule, ()>>();
		}
	}

	#[test]
	fn test_contents_parse_without_braces() {
		let alloc = crate::Arena::new();
		for (src, count) in [("color:black", 1), ("color:black;width:auto", 2), ("a:b;}c:d", 2), ("", 0)] {
			let lexer = css_lexer::Lexer::new(&EmptyAtomSet::ATOMS, src);
			let mut parser = crate::Parser::new(&alloc, src, lexer);
			let contents = parser.parse_entirely::<BlockContents<Decl, Rule, ()>>().output.unwrap();
			assert_eq!(contents.declarations.len(), count, "{src:?}");
		}
	}

	#[test]
	fn test_unparseable_at_rule_does_not_fail_the_block() {
		let alloc = crate::Arena::new();
		for src in ["{@x}", "{@x (}", "{a:b;@x (}", "{@x (", "{@x{a:b}}"] {
			let lexer = css_lexer::Lexer::new(&EmptyAtomSet::ATOMS, src);
			let mut parser = crate::Parser::new(&alloc, src, lexer);
			assert!(parser.parse::<Block<Decl, Rule, ()>>().is_ok(), "{src:?} should parse as a Block");
		}
	}
}
