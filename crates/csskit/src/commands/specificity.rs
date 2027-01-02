use super::prelude::*;
use crate::commands::{Extract, OutputFormat};
use css_ast::specificity::ToSpecificity;
use css_ast::{NodeVisitor, SelectorList, StyleRule, Visit, VisitNode, Visitable, visitor};
use css_lexer::{LineIndex, Span};
use css_parse::ToCursors;
use serde::Serialize;
use std::alloc::Allocator;

#[derive(Serialize, Debug)]
pub struct SpecificityRow {
	selector: String,
	a: u8,
	b: u8,
	c: u8,
}

fn extract_selector_list(
	selector_list: &SelectorList,
	tokens: &Tokens,
	src: &str,
	out: &mut Vec<(Span, SpecificityRow)>,
) {
	for (compound, _) in &selector_list.0 {
		let span = compound.to_span(tokens);
		let s = compound.specificity();
		let selector = src[span.start().into()..span.end().into()].trim().to_string();
		out.push((span, SpecificityRow { selector, a: s.0, b: s.1, c: s.2 }));
	}
}

struct SpecificityVisitor<'a, 'out> {
	tokens: &'a Tokens<'a>,
	source: &'a str,
	out: &'out mut Vec<(Span, SpecificityRow)>,
}

impl<'a, 'out> SpecificityVisitor<'a, 'out> {
	fn new(tokens: &'a Tokens<'a>, source: &'a str, out: &'out mut Vec<(Span, SpecificityRow)>) -> Self {
		Self { tokens, source, out }
	}
}

#[visitor]
impl<'src, 'out> Visit<'_> for SpecificityVisitor<'src, 'out> {
	fn visit_style_rule<'a>(&mut self, rule: &StyleRule<'a>) {
		extract_selector_list(&rule.rule.prelude, self.tokens, self.source, self.out);
	}
}

#[derive(Debug, Args)]
pub struct Specificity {
	#[command(flatten)]
	input: InputArgs,

	/// Output format
	#[arg(short, long, value_enum, default_value_t = OutputFormat::Text)]
	format: OutputFormat,
}

impl Extract for Specificity {
	type Row = SpecificityRow;
	type FileContext = ();

	fn input(&self) -> &InputArgs {
		&self.input
	}

	fn format(&self) -> OutputFormat {
		self.format
	}

	fn try_content(&self, src: &str, alloc: &Arena, out: &mut Vec<(Span, Self::Row)>) -> bool {
		let lexer = Lexer::new(&CssAtomSet::ATOMS, src);
		let mut parser = Parser::new(alloc, src, lexer);
		let result = parser.parse_entirely::<SelectorList>();
		if let Some(selector_list) = result.output.filter(|_| result.errors.is_empty()) {
			extract_selector_list(&selector_list, &result.tokens, src, out);
			return true;
		}
		false
	}

	fn extract<'a>(&self, stylesheet: &StyleSheet<'a>, tokens: &Tokens, src: &str, out: &mut Vec<(Span, Self::Row)>) {
		let mut visitor = SpecificityVisitor::new(tokens, src, out);
		let _ = stylesheet.accept(&mut visitor);
	}

	fn render_text<A: Allocator>(
		&self,
		_ctx: &(),
		_file: &str,
		_src: &str,
		_index: &LineIndex<'_, A>,
		_span: Span,
		row: &Self::Row,
		_color: bool,
	) {
		println!("{} ({},{},{})", row.selector, row.a, row.b, row.c);
	}
}
