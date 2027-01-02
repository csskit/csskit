use super::prelude::*;
use crate::{
	commands::{Extract, OutputFormat},
	green,
};
use css_ast::visit::NodeId;
use css_lexer::{Cursor, LineIndex, SourceOffset, Span};
use css_parse::{NodeWithMetadata, ParserReturn, SourceCursor, SourceCursorSink};
use csskit_ast::{CsskitAtomSet, QuerySelectorList, SelectorMatcher};
use csskit_highlight::{AnsiHighlightCursorStream, DefaultAnsiTheme, TokenHighlighter};
use itertools::Itertools;
use serde::Serialize;
use std::alloc::Allocator;
use std::collections::BTreeMap;
use strsim::levenshtein;

#[derive(Debug, Args)]
#[command(after_help = "Examples:
  csskit find style-rule *.css # Find all style rules
  csskit find ':important' *.css # Find all declarations with `!important`
  csskit find ':prefixed' *.css # Find all vendor prefixed rules and declarations
  csskit find 'media-rule > style-rule' *.css # Find all style-rules within media-rules
  csskit find '[name=color]' *.css # Find all rules or declarations with the name `color`.

Try using `csskit tree file.css` to see what can be selected for.
")]
pub struct Find {
	/// Selector pattern (e.g., "style-rule", ":important", "media-rule > syle-rule")
	selector: String,

	#[command(flatten)]
	input: InputArgs,

	/// Show match count per file instead of matches
	#[arg(long, conflicts_with = "group")]
	count: bool,

	/// Show a count per node type and name instead of matches
	#[arg(long)]
	group: bool,

	/// Output format
	#[arg(short, long, value_enum, default_value_t = OutputFormat::Text)]
	format: OutputFormat,
}

#[derive(Serialize)]
pub struct FindData {
	#[serde(rename = "type")]
	kind: String,
	text: String,
}

fn line_bounds(source: &str, offset: usize) -> (usize, usize) {
	let start = source[..offset].rfind('\n').map_or(0, |i| i + 1);
	let end = source[offset..].find('\n').map_or(source.len(), |i| offset + i);
	(start, end)
}

const GROUP_TEXT_LIMIT: usize = 120;

/// Collapse the source text of a match onto a single line, truncating nodes that carry a whole block.
fn one_line(text: &str) -> String {
	let mut out = String::new();
	let mut len = 0;
	let mut space = false;
	for ch in text.chars() {
		if ch.is_whitespace() {
			space = !out.is_empty();
			continue;
		}
		if space {
			out.push(' ');
			len += 1;
			space = false;
		}
		if len >= GROUP_TEXT_LIMIT {
			out.push_str("...");
			break;
		}
		out.push(ch);
		len += 1;
	}
	out
}

impl Find {
	pub fn run(&self, config: GlobalConfig) -> CliResult {
		let selector_alloc = Arena::default();
		let result = self.parse_selectors(&selector_alloc);

		if !result.errors.is_empty() || result.output.as_ref().is_some_and(|n| n.metadata().is_invalid) {
			if let Some(err) = result.errors.first() {
				eprintln!("error: {}", err.message(&self.selector));
			} else {
				eprintln!("Invalid selector '{}'", self.selector);
			}
			self.suggest_types(&self.selector);
			return Err(CliError::ParseFailed);
		}

		let Some(selectors) = result.output else {
			eprintln!("error: failed to parse selector");
			self.suggest_types(&self.selector);
			return Err(CliError::ParseFailed);
		};

		if matches!(self.format, OutputFormat::Json) {
			// In JSON mode, --count and --group are ignored: consumers derive
			// both from the results array.
			Extract::run(self, config)
		} else if self.count {
			self.output_count(&selectors, &result.tokens)
		} else if self.group {
			self.output_group(&selectors, &result.tokens)
		} else {
			Extract::run(self, config)
		}
	}

	fn output_group(&self, selectors: &QuerySelectorList, query_tokens: &Tokens) -> CliResult {
		let alloc = Arena::default();
		let mut groups: BTreeMap<(&'static str, String), usize> = BTreeMap::new();
		let mut total = 0;

		for (_, source) in self.input.sources()? {
			let src = css_parse::String::from_reader_in(source, &alloc)?.into_str();

			let lexer = Lexer::new(&CssAtomSet::ATOMS, src);
			let mut parser = Parser::new(&alloc, src, lexer);
			let result = parser.parse_entirely::<StyleSheet>();
			let Some(stylesheet) = result.output else { continue };
			let matcher = SelectorMatcher::new(selectors, &self.selector, &result.tokens, src, query_tokens);
			for matched in matcher.run(&stylesheet) {
				let text = &src[usize::from(matched.span.start())..usize::from(matched.span.end())];
				*groups.entry((matched.node_id.tag_name(), one_line(text))).or_default() += 1;
				total += 1;
			}
		}

		for ((kind, text), count) in &groups {
			println!("{count}\t{kind}\t{text}");
		}
		println!("\nTotal: {total}");

		Ok(())
	}

	fn output_count(&self, selectors: &QuerySelectorList, query_tokens: &Tokens) -> CliResult {
		let alloc = Arena::default();
		let mut total = 0;
		let mut files = 0;

		for (filename, source) in self.input.sources()? {
			let src = css_parse::String::from_reader_in(source, &alloc)?.into_str();

			let lexer = Lexer::new(&CssAtomSet::ATOMS, src);
			let mut parser = Parser::new(&alloc, src, lexer);
			let result = parser.parse_entirely::<StyleSheet>();
			let Some(stylesheet) = result.output else { continue };
			let matcher = SelectorMatcher::new(selectors, &self.selector, &result.tokens, src, query_tokens);
			let count = matcher.count(&stylesheet);
			if count == 0 {
				continue;
			}

			println!("{filename}:{count}");
			files += 1;
			total += count;
		}

		if files > 1 {
			println!("\nTotal: {total}");
		}

		Ok(())
	}

	fn suggest_types(&self, input: &str) {
		let type_name = input.split(|c: char| c == ':' || c.is_whitespace()).next().unwrap_or(input);
		if type_name == "*" || type_name.is_empty() {
			return;
		}

		let suggestions: Vec<_> = NodeId::all_variants()
			.map(|id| id.tag_name())
			.map(|name| (name, levenshtein(name, type_name)))
			.sorted_by(|(_, a), (_, b)| a.cmp(b))
			.enumerate()
			.take_while_inclusive(|(i, (_, score))| *i < 4 && *score < 4)
			.collect();

		if !suggestions.is_empty() {
			eprintln!("\nDid you mean:");
			for (_, (s, _)) in suggestions {
				eprintln!("  {s}");
			}
		}
		eprintln!("\nRun 'csskit tree' to see all node types.");
	}

	fn parse_selectors<'b>(&'b self, alloc: &'b Arena) -> ParserReturn<'b, QuerySelectorList<'b>> {
		let lexer = Lexer::new(&CsskitAtomSet::ATOMS, &self.selector);
		let mut parser = Parser::new(alloc, &self.selector, lexer);
		parser.parse_entirely::<QuerySelectorList>()
	}
}

impl Extract for Find {
	type Row = FindData;
	type FileContext = TokenHighlighter;

	fn input(&self) -> &InputArgs {
		&self.input
	}

	fn format(&self) -> OutputFormat {
		self.format
	}

	fn build_context<'a>(&self, stylesheet: &StyleSheet<'a>, tokens: &Tokens, _src: &str) -> TokenHighlighter {
		let mut highlighter = TokenHighlighter::new();
		highlighter.highlight(stylesheet, tokens);
		highlighter
	}

	fn extract<'a>(&self, stylesheet: &StyleSheet<'a>, tokens: &Tokens, src: &str, out: &mut Vec<(Span, FindData)>) {
		let alloc = Arena::default();
		let query = self.parse_selectors(&alloc);
		let Some(selectors) = query.output else { return };
		for matched in SelectorMatcher::new(&selectors, &self.selector, tokens, src, &query.tokens).run(stylesheet) {
			let start = usize::from(matched.span.start());
			let end = usize::from(matched.span.end());
			let text = src[start..end].to_string();
			out.push((matched.span, FindData { kind: matched.node_id.tag_name().to_string(), text }));
		}
	}

	fn render_text<A: Allocator>(
		&self,
		ctx: &TokenHighlighter,
		_file: &str,
		src: &str,
		index: &LineIndex<'_, A>,
		span: Span,
		_row: &FindData,
		color: bool,
	) {
		let (line, col) = index.line_and_column(span);
		let (start, end) = line_bounds(src, span.start().into());

		if color {
			print!("{}:{}:", green(line + 1), green(col + 1));
			let line_text = &src[start..end];
			let line_lexer = Lexer::new(&CssAtomSet::ATOMS, line_text);
			let mut line_output = String::new();
			let mut cursor_stream = AnsiHighlightCursorStream::new(&mut line_output, ctx, DefaultAnsiTheme);
			for cursor in line_lexer {
				let global_offset = SourceOffset(cursor.offset().0 + start as u32);
				let global_cursor = Cursor::new(global_offset, cursor.token());
				let sc = SourceCursor::from(global_cursor, cursor.str_slice(line_text));
				cursor_stream.append(sc);
			}
			println!("{}", line_output);
		} else {
			println!("{}:{}:{}", line + 1, col + 1, &src[start..end]);
		}
	}
}
