use super::prelude::*;
use clap::ValueEnum;
use css_lexer::{LineIndex, Span};
use serde::Serialize;
use std::alloc::Allocator;

/// Position metadata for a single result within a file.
#[derive(Serialize, Debug, Clone)]
pub struct Location {
	pub line: u32,
	pub column: u32,
	pub start: usize,
	pub end: usize,
}

impl Location {
	pub fn from_span<A: Allocator>(span: Span, index: &LineIndex<'_, A>) -> Self {
		let (line, col) = index.line_and_column(span);
		Self { line: line + 1, column: col + 1, start: usize::from(span.start()), end: usize::from(span.end()) }
	}
}

/// A single extracted result: position + command-specific payload.
#[derive(Serialize, Debug)]
pub struct Record<T: Serialize> {
	#[serde(flatten)]
	pub location: Location,
	#[serde(flatten)]
	pub data: T,
}

/// Error kinds for machine-readable failure records.
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorKind {
	ParseError,
	Io,
}
/// Machine-readable error attached to a file envelope on failure.
#[derive(Serialize, Debug)]
pub struct ErrorRecord {
	pub kind: ErrorKind,
	pub message: String,
}

/// Per-file result envelope emitted in JSON mode.
#[derive(Serialize, Debug)]
pub struct FileEnvelope<T: Serialize> {
	pub file: String,
	pub ok: bool,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub error: Option<ErrorRecord>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub results: Option<Vec<Record<T>>>,
}

impl<T: Serialize> FileEnvelope<T> {
	pub fn ok(file: impl Into<String>, results: Vec<Record<T>>) -> Self {
		Self { file: file.into(), ok: true, error: None, results: Some(results) }
	}

	pub fn err(file: impl Into<String>, error: ErrorRecord) -> Self {
		Self { file: file.into(), ok: false, error: Some(error), results: None }
	}
}

/// Top-level JSON output wrapper.
#[derive(Serialize, Debug)]
pub struct OutputEnvelope<T: Serialize> {
	pub files: Vec<FileEnvelope<T>>,
}

/// Output format for extraction commands.
#[derive(Debug, Clone, Copy, Default, ValueEnum)]
pub enum OutputFormat {
	/// Human-readable text output
	#[default]
	Text,
	/// JSON array output
	Json,
}

/// Trait for a command that walks a CSS AST and emits records.
///
/// Implementors define:
/// - `Row`: the command-specific data payload
/// - `extract()`: walk one parsed stylesheet and collect (span, row) pairs
/// - `render_text()`: format one row for text output
///
/// The framework (`run()`) handles:
/// - Looping over input files
/// - Parsing each to a StyleSheet
/// - Calling `extract()` and dispatching to text or JSON output
/// - Per-file envelopes in JSON mode (always emitted, even for empty results)
/// - Error handling and file headers (text mode)
pub trait Extract: Sized {
	/// The command-specific payload type.
	type Row: Serialize;

	/// Per-file context computed after parsing, before rendering.
	type FileContext: Default;

	/// Return reference to input args.
	fn input(&self) -> &InputArgs;

	/// Return the chosen output format.
	fn format(&self) -> OutputFormat;

	/// Walk the stylesheet, which was parsed with `tokens`, and emit (span, row) pairs into `out`.
	fn extract<'a>(&self, stylesheet: &StyleSheet<'a>, tokens: &Tokens, src: &str, out: &mut Vec<(Span, Self::Row)>);

	/// Format one row for text output.
	#[allow(clippy::too_many_arguments)]
	fn render_text<A: Allocator>(
		&self,
		ctx: &Self::FileContext,
		file: &str,
		src: &str,
		index: &LineIndex<'_, A>,
		span: Span,
		row: &Self::Row,
		color: bool,
	);

	/// Build the per-file context from the parsed stylesheet, its tokens and its source.
	fn build_context<'a>(&self, _stylesheet: &StyleSheet<'a>, _tokens: &Tokens, _src: &str) -> Self::FileContext {
		Self::FileContext::default()
	}

	/// Whether to print a filename header before each file's rows in text mode.
	fn show_file_header(&self) -> bool {
		true
	}

	/// Called in text mode just before a file's rows are rendered, after the file header.
	fn render_file_preamble(&self, _file: &str, _row_count: usize, _color: bool) {}

	/// Called in text mode when a file yields no rows.
	fn on_no_results(&self, _file: &str) {}

	/// Try parsing source as raw content before falling back to StyleSheet.
	/// Return true if handled.
	fn try_content(&self, _src: &str, _alloc: &Arena, _out: &mut Vec<(Span, Self::Row)>) -> bool {
		false
	}

	/// Parse and extract from one file. Returns Ok(rows) or Err(error_record).
	/// `on_stylesheet` is called with the stylesheet while still in scope.
	fn parse_and_extract_file(
		&self,
		file: &str,
		src: &str,
		alloc: &Arena,
		on_stylesheet: &mut dyn for<'a> FnMut(&StyleSheet<'a>, &Tokens<'a>),
	) -> Result<Vec<(Span, Self::Row)>, ErrorRecord> {
		let mut rows = Vec::new();
		if self.try_content(src, alloc, &mut rows) {
			return Ok(rows);
		}

		let lexer = Lexer::new(&CssAtomSet::ATOMS, src);
		let mut parser = Parser::new(alloc, src, lexer);
		let result = parser.parse_entirely::<StyleSheet>();

		if let Some(stylesheet) = result.output {
			on_stylesheet(&stylesheet, &result.tokens);
			self.extract(&stylesheet, &result.tokens, src, &mut rows);
			Ok(rows)
		} else {
			let message = result
				.errors
				.first()
				.map(|e| {
					if matches!(self.format(), OutputFormat::Text) {
						eprintln!("{}", crate::commands::format_diagnostic_error(e, src, file));
					}
					e.message(src).to_string()
				})
				.unwrap_or_else(|| "parse failed".to_string());
			Err(ErrorRecord { kind: ErrorKind::ParseError, message })
		}
	}

	/// Run the command: loop files, parse, extract, render.
	fn run(&self, config: GlobalConfig) -> CliResult {
		let alloc = Arena::default();
		let mut envelopes: Vec<FileEnvelope<Self::Row>> = Vec::new();
		let mut first_file = true;

		for (filename, source) in self.input().sources()? {
			let src = match css_parse::String::from_reader_in(source, &alloc) {
				Ok(src) => src.into_str(),
				Err(e) => {
					match self.format() {
						OutputFormat::Json => {
							envelopes.push(FileEnvelope::err(
								filename,
								ErrorRecord { kind: ErrorKind::Io, message: e.to_string() },
							));
						}
						OutputFormat::Text => {
							eprintln!("{filename}: {e}");
						}
					}
					continue;
				}
			};

			let mut ctx = Self::FileContext::default();
			let mut on_stylesheet = |ss: &StyleSheet, tokens: &Tokens| {
				if matches!(self.format(), OutputFormat::Text) {
					ctx = self.build_context(ss, tokens, src);
				}
			};

			match self.parse_and_extract_file(filename, src, &alloc, &mut on_stylesheet) {
				Ok(rows) => match self.format() {
					OutputFormat::Text => {
						if rows.is_empty() {
							self.on_no_results(filename);
						} else {
							if !first_file {
								println!();
							}
							first_file = false;
							if self.show_file_header() {
								if config.colors() {
									println!("{}", crate::magenta(filename));
								} else {
									println!("{}", filename);
								}
							}
							self.render_file_preamble(filename, rows.len(), config.colors());
							let index = LineIndex::new_in(src, &alloc);
							for (span, row) in &rows {
								self.render_text(&ctx, filename, src, &index, *span, row, config.colors());
							}
						}
					}
					OutputFormat::Json => {
						let index = LineIndex::new_in(src, &alloc);
						let records = rows
							.into_iter()
							.map(|(span, data)| Record { location: Location::from_span(span, &index), data })
							.collect();
						envelopes.push(FileEnvelope::ok(filename, records));
					}
				},
				Err(err) => {
					match self.format() {
						OutputFormat::Json => envelopes.push(FileEnvelope::err(filename, err)),
						OutputFormat::Text => {} // already printed in parse_and_extract_file
					}
				}
			}
		}

		if matches!(self.format(), OutputFormat::Json) {
			println!("{}", serde_json::to_string_pretty(&OutputEnvelope { files: envelopes })?);
		}

		Ok(())
	}
}
