use crate::{
	AssociatedWhitespaceRules, CommentStyle, CowStr, Cursor, Kind, KindSet, QuoteStyle, SourceOffset, Token,
	small_str_buf::SmallStrBuf,
	syntax::{
		ParseEscape,
		identifier::{is_ident, is_ident_start},
		is_newline,
	},
};
use source_tools::SourceCursor as GenericSourceCursor;
use std::alloc::Allocator;
use std::fmt::{Display, Formatter, Result, Write};
use std::{char::REPLACEMENT_CHARACTER, str::Chars};

#[derive(Clone)]
struct ParsedChars<'a> {
	chars: Chars<'a>,
	is_string: bool,
}

impl<'a> ParsedChars<'a> {
	fn new(source: &'a str, is_string: bool) -> Self {
		Self { chars: source.chars(), is_string }
	}

	fn as_str(&self) -> &'a str {
		self.chars.as_str()
	}
}

impl Iterator for ParsedChars<'_> {
	// The decoded code point, and whether it came from an escape sequence.
	type Item = (char, bool);

	fn next(&mut self) -> Option<(char, bool)> {
		loop {
			let before = self.chars.clone();
			let c = self.chars.next()?;
			if c == '\0' {
				return Some((REPLACEMENT_CHARACTER, false));
			}
			if c != '\\' {
				return Some((c, false));
			}
			if self.is_string {
				// When the token is a string, an escaped EOF is not consumed and an escaped
				// newline is consumed without producing a code point.
				// https://drafts.csswg.org/css-syntax-3/#consume-string-token
				match self.chars.clone().next() {
					None => {
						self.chars = before;
						return None;
					}
					Some(c2) if is_newline(c2) => {
						self.chars.next();
						if c2 == '\r' && self.chars.as_str().starts_with('\n') {
							self.chars.next();
						}
						continue;
					}
					_ => {}
				}
			}
			let (c, _) = self.chars.parse_escape_sequence();
			return Some((if c == '\0' { REPLACEMENT_CHARACTER } else { c }, true));
		}
	}
}

/// Wraps [Cursor] with a [str] that represents the underlying character data for this cursor.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceCursor<'a> {
	inner: GenericSourceCursor<'a, Token>,
	should_compact: bool,
	#[cfg(feature = "egg")]
	should_expand: bool,
}

impl<'a> Display for SourceCursor<'a> {
	fn fmt(&self, f: &mut Formatter<'_>) -> Result {
		self.write_to(f)
	}
}

impl<'a> SourceCursor<'a> {
	pub const SPACE: SourceCursor<'static> = SourceCursor::from(Cursor::new(SourceOffset(0), Token::SPACE), " ");
	pub const TAB: SourceCursor<'static> = SourceCursor::from(Cursor::new(SourceOffset(0), Token::TAB), "\t");
	pub const NEWLINE: SourceCursor<'static> = SourceCursor::from(Cursor::new(SourceOffset(0), Token::NEWLINE), "\n");
	pub const FORM_FEED: SourceCursor<'static> =
		SourceCursor::from(Cursor::new(SourceOffset(0), Token::NEWLINE), "\x0C");
	pub const SEMICOLON: SourceCursor<'static> =
		SourceCursor::from(Cursor::new(SourceOffset(0), Token::SEMICOLON), ";");
	pub const EMPTY_COMMENT: SourceCursor<'static> =
		SourceCursor::from(Cursor::new(SourceOffset(0), Token::new_comment(CommentStyle::Block, 4)), "/**/");

	#[inline]
	pub const fn from(cursor: Cursor, source: &'a str) -> Self {
		debug_assert!(
			(cursor.token().len() as usize) == source.len(),
			"A SourceCursor should be constructed with a source that matches the length of the cursor!"
		);
		Self {
			inner: GenericSourceCursor::new(cursor, source),
			should_compact: false,
			#[cfg(feature = "egg")]
			should_expand: false,
		}
	}

	#[inline]
	pub const fn cursor(&self) -> Cursor {
		self.inner.cursor()
	}

	#[inline]
	pub const fn token(&self) -> Token {
		self.inner.cursor().token()
	}

	#[inline]
	pub const fn source(&self) -> &'a str {
		self.inner.source()
	}

	/// Writes this cursor's text, applying its compaction or expansion settings.
	pub fn write_to<W: Write + ?Sized>(&self, f: &mut W) -> Result {
		let token = self.token();
		match token.kind() {
			Kind::Eof => Ok(()),
			#[cfg(feature = "egg")]
			Kind::String if self.should_expand => self.fmt_expanded_string(f),
			Kind::String if self.should_compact && (token.contains_escape_chars() || self.contains_quote()) => {
				self.fmt_compacted_string(f)
			}
			Kind::String => {
				let quote = match token.quote_style() {
					QuoteStyle::Single => '\'',
					QuoteStyle::Double => '"',
					QuoteStyle::None => unreachable!(),
				};
				f.write_char(quote)?;
				f.write_str(&self.inner.source()[1..(token.len() as usize) - token.has_close_quote() as usize])?;
				f.write_char(quote)
			}
			Kind::Delim
			| Kind::Colon
			| Kind::Semicolon
			| Kind::Comma
			| Kind::LeftSquare
			| Kind::LeftParen
			| Kind::RightSquare
			| Kind::RightParen
			| Kind::LeftCurly
			| Kind::RightCurly
			| Kind::Bang => f.write_char(token.char().unwrap()),
			kind if let Some(char) = kind.char() => f.write_char(char),
			_ if self.should_compact => self.fmt_compacted(f),
			#[cfg(feature = "egg")]
			_ if self.should_expand => self.fmt_expanded(f),
			_ => f.write_str(self.inner.source()),
		}
	}

	/// True when this is a percentage token, such as `1%`.
	#[inline]
	pub fn is_percentage(&self) -> bool {
		let token = self.token();
		token == Kind::Dimension && token.len() - token.numeric_len() == 1 && self.source().ends_with('%')
	}

	pub fn with_quotes(&self, quote_style: QuoteStyle) -> Self {
		let cursor = self.inner.cursor().map_token(|token| token.with_quotes(quote_style));
		Self {
			inner: GenericSourceCursor::new(cursor, self.inner.source()),
			should_compact: self.should_compact,
			#[cfg(feature = "egg")]
			should_expand: self.should_expand,
		}
	}

	/// Returns the [QuoteStyle] which needs fewer escapes to write this string's characters, preferring
	/// [QuoteStyle::Double] on a tie. Returns [QuoteStyle::None] for tokens which are not strings.
	pub fn fewest_escapes_quotes(&self) -> QuoteStyle {
		if self.token().kind() != Kind::String {
			return QuoteStyle::None;
		}
		let (double, single) = self.parsed_chars().fold((0usize, 0usize), |(double, single), (ch, _)| match ch {
			'"' => (double + 1, single),
			'\'' => (double, single + 1),
			_ => (double, single),
		});
		if double > single { QuoteStyle::Single } else { QuoteStyle::Double }
	}

	fn contains_quote(&self) -> bool {
		let quote = if self.token().quote_style() == QuoteStyle::Single { '\'' } else { '"' };
		self.content_slice().contains(quote)
	}

	pub fn with_associated_whitespace(&self, rules: AssociatedWhitespaceRules) -> Self {
		let cursor = self.inner.cursor().map_token(|token| token.with_associated_whitespace(rules));
		Self {
			inner: GenericSourceCursor::new(cursor, self.inner.source()),
			should_compact: self.should_compact,
			#[cfg(feature = "egg")]
			should_expand: self.should_expand,
		}
	}

	pub fn with_significant_whitespace(&self, significant: bool) -> Self {
		let cursor = self.inner.cursor().map_token(|token| token.with_significant_whitespace(significant));
		Self {
			inner: GenericSourceCursor::new(cursor, self.inner.source()),
			should_compact: self.should_compact,
			#[cfg(feature = "egg")]
			should_expand: self.should_expand,
		}
	}

	/// Returns a new `SourceCursor` with the `should_compact` flag set.
	///
	/// With the `should_compact` flag set, the cursor will format with optimised displays of:
	/// - Numbers: Remove leading zeros (`0.8` -> `.8`), trailing zeros (`1.0` -> `1`), redundant `+` sign
	/// - Idents/Functions/AtKeywords: Write UTF-8 instead of escape codes
	/// - Dimensions: Same as numbers for the number part, and same as Idents for the unit part
	/// - Whitespace: Normalize to a single space
	///
	pub fn compact(&self) -> SourceCursor<'a> {
		Self {
			inner: self.inner,
			should_compact: true,
			#[cfg(feature = "egg")]
			should_expand: false,
		}
	}

	/// Returns a new `SourceCursor` with the `should_expand` flag set.
	///
	/// With the `should_expand` flag set, the cursor will format with verbose displays of:
	/// - Numbers: Padded with leading zeros and trailing decimal places (`1` -> `000001.00000000`)
	/// - Idents/Functions/AtKeywords: Each character as `\XXXXXX ` escape codes
	/// - Dimensions: Same as numbers for the number part, and same as Idents for the unit part
	/// - Whitespace: Expanded to multiple characters
	///
	#[cfg(feature = "egg")]
	pub fn expand(&self) -> SourceCursor<'a> {
		Self { inner: self.inner, should_compact: false, should_expand: true }
	}

	/// Checks if calling `compact().fmt(..)` _might_ produce different output than `fmt(..)`.
	///
	/// This can be used to check, rather than a full allocation & display, e.g. `format!("{}", sc.compact())`.
	///
	/// - Whitespace: returns `true` if len > 1
	/// - Ident/Function/AtKeyword/Hash: returns `true` if contains escape chars
	/// - Number: returns `true` if the compacted number is shorter
	/// - Dimension: combines number and unit checks
	#[inline]
	pub fn may_compact(&self) -> bool {
		let token = self.token();
		match token.kind() {
			Kind::Whitespace => token.len() > 1,
			Kind::Ident | Kind::Function | Kind::AtKeyword | Kind::Hash => token.contains_escape_chars(),
			Kind::Number => self.can_compact_number(),
			Kind::Dimension => {
				self.can_compact_number()
					|| self.inner.source()[(self.token().numeric_len() as usize)..]
						.bytes()
						.any(|b| b == b'\\' || b == 0)
			}
			_ => false,
		}
	}

	#[inline]
	fn can_compact_number(&self) -> bool {
		let mut digits = SmallStrBuf::new();
		self.compact_number(&mut digits).is_some_and(|number| number.len() < self.token().numeric_len() as usize)
	}

	#[inline]
	fn numeric_source(&self) -> &'a str {
		&self.inner.source()[..self.token().numeric_len() as usize]
	}

	#[inline]
	fn exceeds_f32_precision(&self) -> bool {
		self.token().value().abs() >= 16_777_216.0
	}

	/// Integer and fraction digits of a plain decimal source (no exponent) whose digits `f32` round-trips exactly,
	/// without the integer's leading zeros or the fraction's trailing zeros.
	#[inline]
	fn short_decimal_source(&self) -> Option<(&'a str, &'a str)> {
		let source = self.numeric_source().trim_start_matches(['+', '-']);
		if source.len() > 15 {
			return None;
		}
		let (int_digits, frac_digits) = source.split_once('.')?;
		if !int_digits.bytes().chain(frac_digits.bytes()).all(|b| b.is_ascii_digit()) {
			return None;
		}
		let int_digits = int_digits.trim_start_matches('0');
		let frac_digits = frac_digits.trim_end_matches('0');
		let significant = match (int_digits.is_empty(), frac_digits.is_empty()) {
			(false, false) => int_digits.len() + frac_digits.len(),
			(false, true) => int_digits.trim_end_matches('0').len(),
			(true, _) => frac_digits.trim_start_matches('0').len(),
		};
		(significant <= f32::DIGITS as usize).then_some((int_digits, frac_digits))
	}

	/// Decimal point relative to the first significant digit, and the unsigned significant digits.
	fn decimal(source: &str) -> Option<(i64, impl Iterator<Item = u8> + '_)> {
		let source = source.trim_start_matches(['+', '-']);
		let (mantissa, exponent) = source.split_once(['e', 'E']).unwrap_or((source, "0"));
		let exponent = exponent.parse::<i64>().ok()?;
		let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
		let whole = whole.trim_start_matches('0');
		let point = if whole.is_empty() {
			fraction.trim_start_matches('0').len() as i64 - fraction.len() as i64
		} else {
			whole.len() as i64
		};
		let digits = mantissa.trim_matches(['0', '.']);
		let point = if digits.is_empty() { 0 } else { exponent.checked_add(point)? };
		Some((point, digits.bytes().filter(|&b| b != b'.')))
	}

	/// Whether scaling this token by a positive ratio gives exactly the supplied CSS number
	/// (without its unit). Floating-point conversion can round even a round-trippable input.
	pub fn eq_scaled_number(&self, numerator: u32, denominator: u32, number: &str) -> bool {
		// Normalize the two cross products without expanding powers of ten.
		fn product(source: &str, factor: u32) -> Option<(u64, i64)> {
			let (mut exponent, digits) = SourceCursor::decimal(source)?;
			let mut value = 0u64;
			for digit in digits {
				value = value.checked_mul(10)?.checked_add(u64::from(char::from(digit).to_digit(10)?))?;
				exponent = exponent.checked_sub(1)?;
			}
			value = value.checked_mul(u64::from(factor))?;
			while value != 0 && value.is_multiple_of(10) {
				value /= 10;
				exponent = exponent.checked_add(1)?;
			}
			Some((value, exponent))
		}

		if !matches!(self.token().kind(), Kind::Number | Kind::Dimension) || numerator == 0 || denominator == 0 {
			return false;
		}
		let source = self.numeric_source();
		let Some(left) = product(source, numerator) else {
			return false;
		};
		(left.0 == 0 || source.starts_with('-') == number.starts_with('-'))
			&& Some(left) == product(number, denominator)
	}

	fn exact_scientific<'s>(&self, buf: &'s mut SmallStrBuf<16>) -> Option<&'s str> {
		write!(buf, "{:e}", self.token().value().abs()).ok()?;
		let scientific = buf.as_str()?;
		// Rounding distinct values to the same spelling can merge rules on the next pass.
		Self::eq_numeric_source(self.numeric_source().trim_start_matches('-'), scientific).then_some(scientific)
	}

	/// Splits the number into significant digits and a power of ten, or `None` when the source must be kept verbatim.
	///
	/// Integers beyond f32 precision take their digits from source, as the parsed value may be rounded.
	fn compact_number<'s>(&self, buf: &'s mut SmallStrBuf<16>) -> Option<CompactNumber<'s>>
	where
		'a: 's,
	{
		let token = self.token();
		let value = token.value();
		let (digits, exponent) = if token.is_int() {
			let source = self.numeric_source();
			let start = source.bytes().position(|b| !matches!(b, b'+' | b'-' | b'0')).unwrap_or(source.len());
			let digits = &source[start..];
			if digits.is_empty() {
				("0", 0)
			} else {
				let end = digits.bytes().rposition(|b| b != b'0').map_or(0, |i| i + 1);
				(&digits[..end], i32::try_from(digits.len() - end).ok()?)
			}
		} else if let Some((int_digits, frac_digits)) = self.short_decimal_source() {
			buf.append_str(int_digits);
			buf.append_str(frac_digits);
			let joined = buf.as_str()?.trim_start_matches('0');
			let significant = joined.trim_end_matches('0');
			if significant.is_empty() {
				("0", 0)
			} else {
				(significant, (joined.len() - significant.len()) as i32 - frac_digits.len() as i32)
			}
		} else if self.exceeds_f32_precision() {
			return None;
		} else {
			let mut scientific = SmallStrBuf::<16>::new();
			let scientific = self.exact_scientific(&mut scientific)?;
			let (mantissa, exponent) = scientific.split_once('e')?;
			let (int_digits, frac_digits) = mantissa.split_once('.').unwrap_or((mantissa, ""));
			buf.append_str(int_digits);
			buf.append_str(frac_digits);
			(buf.as_str()?, exponent.parse::<i32>().ok()? - frac_digits.len() as i32)
		};
		let sign = if value.is_sign_negative() {
			"-"
		} else if value > 0.0 && token.kind() == Kind::Number && token.sign_is_required() {
			"+"
		} else {
			""
		};
		Some(CompactNumber {
			sign,
			digits,
			exponent,
			keeps_float: token.is_float() && token.numeric_type_is_required(),
			allows_exponent: token.is_float() || !token.numeric_type_is_required(),
		})
	}

	fn fmt_compacted<W: Write + ?Sized>(&self, f: &mut W) -> Result {
		let token = self.token();
		match token.kind() {
			Kind::Whitespace => f.write_str(" "),
			Kind::Ident | Kind::Function | Kind::AtKeyword | Kind::Hash
				if self.should_compact && token.contains_escape_chars() =>
			{
				self.fmt_compacted_ident(f, false)
			}
			Kind::Number => self.fmt_compacted_number(f),
			Kind::Dimension => self.fmt_compacted_dimension(f),
			Kind::Url => self.fmt_compacted_url(f),
			_ => f.write_str(self.inner.source()),
		}
	}

	fn fmt_compacted_number<W: Write + ?Sized>(&self, f: &mut W) -> Result {
		let mut digits = SmallStrBuf::new();
		match self.compact_number(&mut digits) {
			Some(number) => number.write_to(f),
			None => f.write_str(self.numeric_source()),
		}
	}

	fn fmt_compacted_dimension<W: Write + ?Sized>(&self, f: &mut W) -> Result {
		let mut digits = SmallStrBuf::new();
		let unit_lexes_as_exponent = self.unit_lexes_as_exponent();
		let escape_exponent = match self.compact_number(&mut digits) {
			Some(number) if unit_lexes_as_exponent && number.allows_exponent => {
				f.write_str(number.sign)?;
				number.fmt_scientific(f)?;
				false
			}
			Some(number) => {
				number.write_to(f)?;
				unit_lexes_as_exponent
			}
			None => {
				let source = self.numeric_source();
				f.write_str(source)?;
				if unit_lexes_as_exponent && !source.contains(['e', 'E']) {
					f.write_str("e0")?;
				}
				false
			}
		};
		self.fmt_compacted_ident(f, escape_exponent)
	}

	fn unit_lexes_as_exponent(&self) -> bool {
		let mut unit = self.parsed_chars().map(|(ch, _)| ch);
		matches!(unit.next(), Some('e' | 'E')) && {
			let next = unit.next();
			let next = if next == Some('-') { unit.next() } else { next };
			next.is_some_and(|ch| ch.is_ascii_digit())
		}
	}

	fn fmt_compacted_ident<W: Write + ?Sized>(&self, f: &mut W, escape_exponent: bool) -> Result {
		let kind = self.token().kind();
		match kind {
			Kind::AtKeyword => f.write_str("@")?,
			Kind::Hash => f.write_str("#")?,
			_ => {}
		}

		let content = self.content_slice();
		if !escape_exponent && escapes_are_verbatim(content.as_bytes()) {
			f.write_str(content)?;
		} else {
			self.fmt_escaped_ident_chars(f, escape_exponent)?;
		}

		if kind == Kind::Function {
			f.write_str("(")?;
		}

		Ok(())
	}

	fn fmt_escaped_ident_chars<W: Write + ?Sized>(&self, f: &mut W, escape_exponent: bool) -> Result {
		let starts_with_dash = self.parsed_chars().next().is_some_and(|(ch, _)| ch == '-');
		let mut chars = self.parsed_chars();
		let mut char_i = 0;
		while let Some((ch, escaped)) = chars.next() {
			if !escaped && !(char_i == 0 && escape_exponent) {
				f.write_char(ch)?;
			} else {
				// Check if the decoded character is valid at this position unescaped.
				let valid_unescaped = if char_i == 0 && escape_exponent {
					false
				} else if ch == '-' && char_i == 0 {
					chars
						.clone()
						.next()
						.is_some_and(|(next, next_escaped)| next_escaped || next == '-' || is_ident_start(next))
				} else if char_i == 0 || (char_i == 1 && starts_with_dash) {
					is_ident_start(ch)
				} else {
					is_ident(ch)
				};
				if valid_unescaped {
					f.write_char(ch)?;
				} else if !ch.is_ascii_hexdigit() && !is_newline(ch) {
					write!(f, "\\{}", ch)?;
				} else {
					write!(f, "\\{:x}", ch as u32)?;
					let next_char = chars.clone().next().map(|(nc, _)| nc);
					let ends_token = next_char.is_none() && self.token().kind() != Kind::Function;
					if ends_token || next_char.is_some_and(|nc| nc.is_ascii_hexdigit() || nc == ' ' || nc == '\t') {
						f.write_char(' ')?;
					}
				}
			}
			char_i += 1;
		}
		Ok(())
	}

	fn compact_url_content(&self) -> &str {
		let url_content = self.content_slice();
		let whitespace = [' ', '\t', '\n', '\r', '\x0C'];
		let start = url_content.len() - url_content.trim_start_matches(whitespace).len();
		let mut end = url_content.trim_end_matches(whitespace).len();
		if end < url_content.len() && url_content[start..end].bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1
		{
			end += 1;
		}
		&url_content[start..end]
	}

	fn fmt_compacted_url<W: Write + ?Sized>(&self, f: &mut W) -> Result {
		f.write_str("url(")?;
		f.write_str(self.compact_url_content())?;
		if self.token().url_has_closing_paren() {
			f.write_str(")")?;
		}
		Ok(())
	}

	fn fmt_compacted_string<W: Write + ?Sized>(&self, f: &mut W) -> Result {
		let quote = match self.token().quote_style() {
			QuoteStyle::Single => '\'',
			QuoteStyle::Double => '"',
			QuoteStyle::None => unreachable!(),
		};
		f.write_char(quote)?;
		let mut chars = self.parsed_chars();
		while let Some((ch, escaped)) = chars.next() {
			if ch == quote {
				f.write_char('\\')?;
				f.write_char(ch)?;
			} else if escaped && (is_newline(ch) || ch == '\\') {
				write!(f, "\\{:x}", ch as u32)?;
				let next_char = chars.clone().next().map(|(nc, _)| nc);
				if next_char.is_some_and(|nc| nc.is_ascii_hexdigit() || nc == ' ' || nc == '\t') {
					f.write_char(' ')?;
				}
			} else {
				f.write_char(ch)?;
			}
		}
		f.write_char(quote)?;
		Ok(())
	}

	#[cfg(feature = "egg")]
	fn fmt_expanded<W: Write + ?Sized>(&self, f: &mut W) -> Result {
		let token = self.token();
		match token.kind() {
			Kind::Whitespace => f.write_str("    "),
			Kind::Ident | Kind::Function | Kind::AtKeyword | Kind::Hash => self.fmt_expanded_ident(f),
			Kind::Number => self.fmt_expanded_number(f),
			Kind::Dimension => {
				self.fmt_expanded_number(f)?;
				self.fmt_expanded_ident(f)
			}
			Kind::Url => self.fmt_expanded_url(f),
			_ => f.write_str(self.inner.source()),
		}
	}

	#[cfg(feature = "egg")]
	fn fmt_expanded_number<W: Write + ?Sized>(&self, f: &mut W) -> Result {
		let value = self.token().value();
		if self.exceeds_f32_precision() {
			return f.write_str(self.numeric_source());
		}
		let is_negative = value < 0.0;
		let abs_value = value.abs();
		if is_negative {
			f.write_str("-")?;
		} else {
			f.write_str("+")?;
		}

		if self.token().is_int() {
			return write!(f, "{:010.0}", abs_value);
		}
		if value == 0.0 {
			return f.write_str("0.00000000000000e+0000000000");
		}
		let exp = abs_value.log10().floor() as i32;
		let mantissa = abs_value / 10_f32.powi(exp);
		write!(f, "{:.14}e{:+011}", mantissa, exp)
	}

	#[cfg(feature = "egg")]
	fn fmt_expanded_ident<W: Write + ?Sized>(&self, f: &mut W) -> Result {
		let token = self.token();

		match token.kind() {
			Kind::AtKeyword => f.write_str("@")?,
			Kind::Hash => f.write_str("#")?,
			_ => {}
		}

		for (ch, _) in self.parsed_chars() {
			write!(f, "\\{:06x} ", ch as u32)?;
		}

		if token.kind() == Kind::Function {
			f.write_str("(")?;
		}

		Ok(())
	}

	#[cfg(feature = "egg")]
	fn fmt_expanded_url<W: Write + ?Sized>(&self, f: &mut W) -> Result {
		let token = self.token();
		let leading_len = token.leading_len() as usize;
		let trailing_len = token.trailing_len() as usize;
		let url_prefix = &self.inner.source()[..leading_len];
		let url_content = &self.inner.source()[leading_len..(self.inner.source().len() - trailing_len)];
		f.write_str(url_prefix)?;
		f.write_str("   ")?;
		f.write_str(url_content.trim())?;
		f.write_str("   ")?;
		if token.url_has_closing_paren() {
			f.write_str(")")?;
		}
		Ok(())
	}

	#[cfg(feature = "egg")]
	fn fmt_expanded_string<W: Write + ?Sized>(&self, f: &mut W) -> Result {
		let token = self.token();
		let inner = &self.inner.source()[1..(token.len() as usize) - token.has_close_quote() as usize];
		// Use the opposite quote style to maximize escaping opportunity
		let (open_quote, close_quote, escape_char) = match token.quote_style() {
			QuoteStyle::Single => ('"', '"', '"'),
			QuoteStyle::Double => ('\'', '\'', '\''),
			QuoteStyle::None => unreachable!(),
		};
		f.write_char(open_quote)?;
		for c in inner.chars() {
			if c == escape_char {
				// Escape the quote character
				write!(f, "\\{:06x} ", c as u32)?;
			} else if c.is_ascii() && !c.is_ascii_control() {
				// Escape all printable ASCII as hex
				write!(f, "\\{:06x} ", c as u32)?;
			} else {
				// Non-ASCII or control chars: write as-is or escape
				write!(f, "\\{:06x} ", c as u32)?;
			}
		}
		f.write_char(close_quote)?;
		Ok(())
	}

	// Compare significant digits and the position of the decimal point without rounding through f32.
	fn eq_numeric_source(a: &str, b: &str) -> bool {
		if a == b {
			return true;
		}
		if a.starts_with('-') != b.starts_with('-') {
			return false;
		}
		match (Self::decimal(a), Self::decimal(b)) {
			(Some((x, a)), Some((y, b))) => x == y && a.eq(b),
			_ => false,
		}
	}

	/// Compares compact tokens without rendering them. Preserve identifier case, numeric
	/// type requirements and digits beyond the precision of the token's floating-point value.
	pub fn eq_compact(&self, other: &Self) -> bool {
		let kind = self.token().kind();
		if kind != other.token().kind() {
			return false;
		}
		if kind == Kind::Whitespace {
			let space = |c: &Self| if c.should_compact { " " } else { c.source() };
			return space(self) == space(other);
		}
		if !self.should_compact || !other.should_compact {
			return self.should_compact == other.should_compact && self.source() == other.source();
		}
		if self.token() == other.token() && self.source() == other.source() {
			return true;
		}
		match kind {
			Kind::Number | Kind::Dimension => {
				if kind == Kind::Dimension && (self.is_percentage() != other.is_percentage() || !self.eq_parsed(other))
				{
					return false;
				}
				let (a, b) = (self.token(), other.token());
				a.numeric_type_is_required() == b.numeric_type_is_required()
					&& (!a.numeric_type_is_required() || a.is_int() == b.is_int())
					&& (kind != Kind::Number || a.sign_is_required() == b.sign_is_required())
					&& Self::eq_numeric_source(self.numeric_source(), other.numeric_source())
			}
			Kind::Hash => self.token().hash_is_id_like() == other.token().hash_is_id_like() && self.eq_parsed(other),
			Kind::Url => {
				self.token().url_has_closing_paren() == other.token().url_has_closing_paren()
					&& self.compact_url_content() == other.compact_url_content()
			}
			Kind::Ident | Kind::Function | Kind::AtKeyword | Kind::String => self.eq_parsed(other),
			_ => self.source() == other.source(),
		}
	}

	/// Returns `true` if `self` and `other` have the same content, with escape codes parsed out.
	///
	/// The content of a [SourceCursor] is its source text, ignoring characters that make this token kind, such as the
	/// quotes of a [Kind::String], the `#` of a [Kind::Hash], the `url(` and `)` of a [Kind::Url], or the number of a
	/// [Kind::Dimension].
	///
	/// All content is parsed, and escape codes resolved, So `'a'` and `"\61"` hold the same content.
	pub fn eq_parsed(&self, other: &SourceCursor) -> bool {
		if !self.token().contains_escape_chars() && !other.token().contains_escape_chars() {
			return self.content_slice() == other.content_slice();
		}
		self.content_chars().eq(other.content_chars())
	}

	/// Like [SourceCursor::eq_parsed], but ASCII letters compare without case, so `1Px` and `1px` would return `true`.
	pub fn eq_parsed_ignore_ascii_case(&self, other: &SourceCursor) -> bool {
		if !self.token().contains_escape_chars() && !other.token().contains_escape_chars() {
			let a = self.content_slice();
			let b = other.content_slice();
			if self.token().is_lower_case() && other.token().is_lower_case() {
				return a == b;
			}
			return a.eq_ignore_ascii_case(b);
		}
		let mut a = self.content_chars();
		let mut b = other.content_chars();
		loop {
			match (a.next(), b.next()) {
				(None, None) => return true,
				(Some(x), Some(y)) if x.eq_ignore_ascii_case(&y) => {}
				_ => return false,
			}
		}
	}

	pub fn eq_ignore_ascii_case(&self, other: &str) -> bool {
		debug_assert!(self.token() != Kind::Delim && self.token() != Kind::Url);
		debug_assert!(other.to_ascii_lowercase() == other);
		let source = self.content_slice();
		if !self.token().contains_escape_chars() {
			if source.len() != other.len() {
				return false;
			}
			if self.token().is_lower_case() {
				debug_assert!(source.to_ascii_lowercase() == source);
				return source == other;
			}
			return source.eq_ignore_ascii_case(other);
		}
		let mut chars = self.parsed_chars();
		let mut other_chars = other.chars();
		loop {
			match (chars.next(), other_chars.next()) {
				(None, None) => return true,
				(Some((c, _)), Some(o)) => {
					if !c.eq_ignore_ascii_case(&o) {
						return false;
					}
				}
				_ => return false,
			}
		}
	}

	/// Parse the cursor's content using any allocator that implements the Allocator trait.
	pub fn parse<A: Allocator + Clone + 'a>(&self, allocator: A) -> CowStr<'a, A> {
		debug_assert!(self.token() != Kind::Delim);
		let source = self.content_slice();
		if !self.token().contains_escape_chars() {
			return CowStr::Borrowed(source);
		}
		let mut chars = self.parsed_chars();
		let mut vec: Option<Vec<u8, A>> = None;
		let mut yielded_len = 0;
		loop {
			let rest = chars.as_str();
			let Some((c, escaped)) = chars.next() else { break };
			if let Some(vec) = &mut vec {
				let mut buf = [0; 4];
				vec.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
			} else if escaped || rest.len() - chars.as_str().len() != c.len_utf8() {
				let mut v = Vec::new_in(allocator.clone());
				v.extend_from_slice(&source.as_bytes()[..source.len() - rest.len()]);
				let mut buf = [0; 4];
				v.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
				vec = Some(v);
			}
			yielded_len = source.len() - chars.as_str().len();
		}
		match vec {
			Some(vec) => {
				let (ptr, allocator) = Box::into_raw_with_allocator(vec.into_boxed_slice());
				// SAFETY: The source is valid UTF-8, so the slice is valid UTF-8
				unsafe { CowStr::Owned(Box::from_raw_in(ptr as *mut str, allocator)) }
			}
			None => CowStr::Borrowed(&source[..yielded_len]),
		}
	}

	/// Parse the cursor's content to ASCII lowercase using any allocator that implements the Allocator trait.
	pub fn parse_ascii_lower<A: Allocator + Clone + 'a>(&self, allocator: A) -> CowStr<'a, A> {
		debug_assert!(self.token() != Kind::Delim);
		let source = self.content_slice();
		if !self.token().contains_escape_chars() && self.token().is_lower_case() {
			return CowStr::Borrowed(source);
		}
		let mut vec: Vec<u8, A> = Vec::new_in(allocator.clone());
		for (c, _) in self.parsed_chars() {
			let mut buf = [0; 4];
			vec.extend_from_slice(c.to_ascii_lowercase().encode_utf8(&mut buf).as_bytes());
		}
		let (ptr, allocator) = Box::into_raw_with_allocator(vec.into_boxed_slice());
		// SAFETY: The source is valid UTF-8, so the slice is valid UTF-8
		unsafe { CowStr::Owned(Box::from_raw_in(ptr as *mut str, allocator)) }
	}

	fn content_slice(&self) -> &'a str {
		let start = self.token().leading_len() as usize;
		let end = self.source().len() - self.token().trailing_len() as usize;
		&self.source()[start..end]
	}

	fn parsed_chars(&self) -> ParsedChars<'a> {
		ParsedChars::new(self.content_slice(), self.token().kind() == Kind::String)
	}

	/// Iterates over decoded token content, excluding delimiters and the numeric part of dimensions.
	pub fn content_chars(&self) -> impl Iterator<Item = char> + 'a {
		self.parsed_chars().map(|(c, _)| c)
	}
}

fn escapes_are_verbatim(bytes: &[u8]) -> bool {
	let mut i = 0;
	while i < bytes.len() {
		match bytes[i] {
			0 => return false,
			b'\\' => match bytes.get(i + 1) {
				Some(&b) if b.is_ascii_punctuation() && b != b'-' && b != b'_' => i += 2,
				_ => return false,
			},
			_ => i += 1,
		}
	}
	true
}

impl PartialEq<Kind> for SourceCursor<'_> {
	fn eq(&self, other: &Kind) -> bool {
		self.token() == *other
	}
}

impl PartialEq<CommentStyle> for SourceCursor<'_> {
	fn eq(&self, other: &CommentStyle) -> bool {
		self.token() == *other
	}
}

impl From<SourceCursor<'_>> for KindSet {
	fn from(cursor: SourceCursor<'_>) -> Self {
		cursor.token().into()
	}
}

impl PartialEq<KindSet> for SourceCursor<'_> {
	fn eq(&self, other: &KindSet) -> bool {
		self.token() == *other
	}
}

/// A number decomposed as `sign digits * 10^exponent`.
struct CompactNumber<'s> {
	sign: &'static str,
	/// Significant digits, without leading or trailing zeros (`"0"` for zero).
	digits: &'s str,
	exponent: i32,
	/// Decimal notation must keep a `.0` so the number is not read as an `<integer>`.
	keeps_float: bool,
	allows_exponent: bool,
}

impl CompactNumber<'_> {
	fn len(&self) -> usize {
		self.sign.len() + self.decimal_len().min(self.scientific_len())
	}

	fn decimal_len(&self) -> usize {
		let digits = self.digits.len();
		let zeros = self.exponent.unsigned_abs() as usize;
		if self.exponent >= 0 { digits + zeros + if self.keeps_float { 2 } else { 0 } } else { digits.max(zeros) + 1 }
	}

	fn scientific_len(&self) -> usize {
		if !self.allows_exponent {
			return usize::MAX;
		}
		let exponent_digits = self.exponent.unsigned_abs().checked_ilog10().map_or(1, |log| log as usize + 1);
		self.digits.len() + 1 + (self.exponent < 0) as usize + exponent_digits
	}

	fn fmt_scientific<W: Write + ?Sized>(&self, f: &mut W) -> Result {
		write!(f, "{}e{}", self.digits, self.exponent)
	}

	fn write_to<W: Write + ?Sized>(&self, f: &mut W) -> Result {
		f.write_str(self.sign)?;
		if self.scientific_len() < self.decimal_len() {
			return self.fmt_scientific(f);
		}
		let zeros = self.exponent.unsigned_abs() as usize;
		if self.exponent >= 0 {
			f.write_str(self.digits)?;
			for _ in 0..zeros {
				f.write_str("0")?;
			}
			return if self.keeps_float { f.write_str(".0") } else { Ok(()) };
		}
		match self.digits.len().checked_sub(zeros) {
			Some(point) if point > 0 => {
				let (int_digits, frac_digits) = self.digits.split_at(point);
				f.write_str(int_digits)?;
				f.write_str(".")?;
				f.write_str(frac_digits)
			}
			_ => {
				f.write_str(".")?;
				for _ in 0..zeros - self.digits.len() {
					f.write_str("0")?;
				}
				f.write_str(self.digits)
			}
		}
	}
}

#[cfg(test)]
mod test {
	use super::escapes_are_verbatim;
	use crate::{Cursor, QuoteStyle, SourceCursor, SourceOffset, Token, Whitespace};
	use std::alloc::Global;
	use std::fmt::Write;

	#[test]
	fn direct_write_propagates_writer_failure() {
		struct FailingWriter;
		impl Write for FailingWriter {
			fn write_str(&mut self, _: &str) -> std::fmt::Result {
				Err(std::fmt::Error)
			}
		}
		for cursor in [
			SourceCursor::SEMICOLON,
			SourceCursor::from(Cursor::new(SourceOffset::ZERO, Token::new_ident(false, false, false, 0, 3)), "foo"),
			SourceCursor::from(
				Cursor::new(SourceOffset::ZERO, Token::new_string(QuoteStyle::Double, true, false, 3)),
				"\"a\"",
			),
		] {
			assert_eq!(cursor.write_to(&mut FailingWriter), Err(std::fmt::Error));
		}
	}

	#[test]
	fn parse_string_line_continuation() {
		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, true, 7));
		assert_eq!(SourceCursor::from(c, "\"foo\\\n\"").parse(Global), "foo");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, true, 8));
		assert_eq!(SourceCursor::from(c, "\"foo\\\r\n\"").parse(Global), "foo");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, true, 7));
		assert_eq!(SourceCursor::from(c, "\"fo\\\no\"").parse(Global), "foo");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, false, true, 5));
		assert_eq!(SourceCursor::from(c, "\"foo\\").parse(Global), "foo");
	}

	#[test]
	fn parse_str_lower() {
		let c = Cursor::new(SourceOffset(0), Token::new_ident(true, false, false, 0, 3));
		assert_eq!(SourceCursor::from(c, "FoO").parse_ascii_lower(Global), "foo");
		assert_eq!(SourceCursor::from(c, "FOO").parse_ascii_lower(Global), "foo");
		assert_eq!(SourceCursor::from(c, "foo").parse_ascii_lower(Global), "foo");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Single, true, false, 5));
		assert_eq!(SourceCursor::from(c, "'FoO'").parse_ascii_lower(Global), "foo");
		assert_eq!(SourceCursor::from(c, "'FOO'").parse_ascii_lower(Global), "foo");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Single, false, false, 4));
		assert_eq!(SourceCursor::from(c, "'FoO").parse_ascii_lower(Global), "foo");
		assert_eq!(SourceCursor::from(c, "'FOO").parse_ascii_lower(Global), "foo");
		assert_eq!(SourceCursor::from(c, "'foo").parse_ascii_lower(Global), "foo");

		let c = Cursor::new(SourceOffset(0), Token::new_url(true, false, false, 4, 1, 6));
		assert_eq!(SourceCursor::from(c, "url(a)").parse_ascii_lower(Global), "a");
		assert_eq!(SourceCursor::from(c, "url(b)").parse_ascii_lower(Global), "b");

		let c = Cursor::new(SourceOffset(0), Token::new_url(true, false, false, 6, 1, 8));
		assert_eq!(SourceCursor::from(c, "\\75rl(A)").parse_ascii_lower(Global), "a");
		assert_eq!(SourceCursor::from(c, "u\\52l(B)").parse_ascii_lower(Global), "b");
		assert_eq!(SourceCursor::from(c, "ur\\6c(C)").parse_ascii_lower(Global), "c");

		let c = Cursor::new(SourceOffset(0), Token::new_url(true, false, false, 8, 1, 10));
		assert_eq!(SourceCursor::from(c, "\\75\\52l(A)").parse_ascii_lower(Global), "a");
		assert_eq!(SourceCursor::from(c, "u\\52\\6c(B)").parse_ascii_lower(Global), "b");
		assert_eq!(SourceCursor::from(c, "\\75r\\6c(C)").parse_ascii_lower(Global), "c");
	}

	#[test]
	fn compact_token_equality() {
		fn compact(source: &str) -> SourceCursor<'_> {
			let token = crate::Lexer::new(&crate::EmptyAtomSet::ATOMS, source).advance();
			SourceCursor::from(Cursor::new(SourceOffset::ZERO, token), source).compact()
		}
		assert!(compact(r"\61 bc").eq_compact(&compact("abc")));
		assert!(!compact("Slide").eq_compact(&compact("slide")));
		assert!(!compact(r"#\31 23").eq_compact(&compact("#123")));
		assert!(compact("url( a )").eq_compact(&compact("url(a)")));
		assert!(compact("1.0px").eq_compact(&compact("1px")));
		assert!(!compact("1px").eq_compact(&compact("1em")));
		assert!(compact("0.00120px").eq_compact(&compact("12e-4px")));
		assert!(!compact("1.000000001").eq_compact(&compact("1.000000002")));
		assert!(!compact("12345678.1px").eq_compact(&compact("12345678.2px")));
		assert!(!compact("1e-60").eq_compact(&compact("2e-60")));
		assert!(!compact("-0").eq_compact(&compact("0")));
		assert!(!compact("16777216px").eq_compact(&compact("16777217px")));
		assert!(compact("  ").eq_compact(&SourceCursor::SPACE));
		assert!(!compact("  ").eq_compact(&SourceCursor::EMPTY_COMMENT));
	}

	#[test]
	fn eq_ignore_ascii_case() {
		let c = Cursor::new(SourceOffset(0), Token::new_ident(false, false, false, 0, 3));
		assert!(SourceCursor::from(c, "foo").eq_ignore_ascii_case("foo"));
		assert!(!SourceCursor::from(c, "foo").eq_ignore_ascii_case("bar"));
		assert!(!SourceCursor::from(c, "fo ").eq_ignore_ascii_case("foo"));
		assert!(!SourceCursor::from(c, "foo").eq_ignore_ascii_case("fooo"));
		assert!(!SourceCursor::from(c, "foo").eq_ignore_ascii_case("ғоо"));

		let c = Cursor::new(SourceOffset(0), Token::new_ident(true, false, false, 0, 3));
		assert!(SourceCursor::from(c, "FoO").eq_ignore_ascii_case("foo"));
		assert!(SourceCursor::from(c, "FOO").eq_ignore_ascii_case("foo"));
		assert!(!SourceCursor::from(c, "foo").eq_ignore_ascii_case("bar"));
		assert!(!SourceCursor::from(c, "fo ").eq_ignore_ascii_case("foo"));
		assert!(!SourceCursor::from(c, "foo").eq_ignore_ascii_case("fooo"));
		assert!(!SourceCursor::from(c, "foo").eq_ignore_ascii_case("ғоо"));

		let c = Cursor::new(SourceOffset(3), Token::new_ident(false, false, false, 0, 3));
		assert!(SourceCursor::from(c, "bar").eq_ignore_ascii_case("bar"));

		let c = Cursor::new(SourceOffset(3), Token::new_ident(false, false, true, 0, 3));
		assert!(SourceCursor::from(c, "bar").eq_ignore_ascii_case("bar"));

		let c = Cursor::new(SourceOffset(3), Token::new_ident(false, false, true, 0, 5));
		assert!(SourceCursor::from(c, "b\\61r").eq_ignore_ascii_case("bar"));

		let c = Cursor::new(SourceOffset(3), Token::new_ident(false, false, true, 0, 7));
		assert!(SourceCursor::from(c, "b\\61\\72").eq_ignore_ascii_case("bar"));

		let c = Cursor::new(SourceOffset(3), Token::new_ident(false, false, true, 0, 5));
		assert!(SourceCursor::from(c, "b\\41r").eq_ignore_ascii_case("bar"));
		assert!(!SourceCursor::from(c, "b\\42r").eq_ignore_ascii_case("bar"));

		let c = Cursor::new(SourceOffset(3), Token::new_ident(false, false, true, 0, 7));
		assert!(SourceCursor::from(c, "b\\41\\52").eq_ignore_ascii_case("bar"));
	}

	#[test]
	fn eq_parsed() {
		let ident = Cursor::new(SourceOffset(0), Token::new_ident(false, false, false, 0, 3));
		let hash = Cursor::new(SourceOffset(0), Token::new_hash(false, true, false, 4, 0));
		assert!(SourceCursor::from(hash, "#foo").eq_parsed(&SourceCursor::from(ident, "foo")));
		let dimension = Cursor::new(SourceOffset(0), Token::new_dimension(true, false, 3, 2, 1.0, 0));
		let px_hash = Cursor::new(SourceOffset(0), Token::new_hash(false, true, false, 3, 0));
		assert!(SourceCursor::from(dimension, "1.0px").eq_parsed(&SourceCursor::from(px_hash, "#px")));

		let url = Cursor::new(SourceOffset(0), Token::new_url(true, false, false, 4, 1, 6));
		assert!(SourceCursor::from(url, "URL(a)").eq_parsed(&SourceCursor::from(url, "url(a)")));

		let single = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Single, true, false, 3));
		let double = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, false, 3));
		assert!(SourceCursor::from(single, "'a'").eq_parsed(&SourceCursor::from(double, "\"a\"")));
		let open = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Single, false, false, 2));
		assert!(SourceCursor::from(open, "'a").eq_parsed(&SourceCursor::from(single, "'a'")));

		let escaped = Cursor::new(SourceOffset(0), Token::new_ident(false, false, true, 0, 5));
		assert!(SourceCursor::from(escaped, "b\\61r").eq_parsed(&SourceCursor::from(ident, "bar")));
		let escaped = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Single, true, true, 5));
		assert!(SourceCursor::from(escaped, "'\\61'").eq_parsed(&SourceCursor::from(single, "'a'")));

		assert!(!SourceCursor::from(ident, "bar").eq_parsed(&SourceCursor::from(ident, "foo")));
	}

	#[test]
	fn eq_parsed_ignore_ascii_case() {
		let upper = Cursor::new(SourceOffset(0), Token::new_ident(true, false, false, 0, 3));
		let lower = Cursor::new(SourceOffset(9), Token::new_ident(false, false, false, 0, 3));
		assert!(SourceCursor::from(upper, "FoO").eq_parsed_ignore_ascii_case(&SourceCursor::from(lower, "foo")));
		assert!(!SourceCursor::from(upper, "FoO").eq_parsed(&SourceCursor::from(lower, "foo")));

		let escaped = Cursor::new(SourceOffset(0), Token::new_ident(false, false, true, 0, 5));
		assert!(SourceCursor::from(escaped, "b\\41r").eq_parsed_ignore_ascii_case(&SourceCursor::from(lower, "bar")));
		assert!(!SourceCursor::from(escaped, "b\\41r").eq_parsed(&SourceCursor::from(lower, "bar")));
	}

	#[test]
	fn write_str() {
		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, false, 5));
		let mut str = String::new();
		write!(str, "{}", SourceCursor::from(c, "'foo'")).unwrap();
		assert_eq!(c.token().quote_style(), QuoteStyle::Double);
		assert_eq!(str, "\"foo\"");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, false, false, 4));
		let mut str = String::new();
		write!(str, "{}", SourceCursor::from(c, "'foo")).unwrap();
		assert_eq!(c.token().quote_style(), QuoteStyle::Double);
		assert_eq!(str, "\"foo\"");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Single, false, false, 4));
		let mut str = String::new();
		write!(str, "{}", SourceCursor::from(c, "\"foo")).unwrap();
		assert_eq!(c.token().quote_style(), QuoteStyle::Single);
		assert_eq!(str, "'foo'");
	}

	#[test]
	fn test_compact_ident_with_escapes() {
		let c = Cursor::new(SourceOffset(0), Token::new_ident(false, false, true, 0, 5));
		let sc = SourceCursor::from(c, r"\66oo");
		assert_eq!(format!("{}", sc), r"\66oo");
		assert_eq!(format!("{}", sc.compact()), "foo");
	}

	#[test]
	fn test_compact_function_with_escapes() {
		let c = Cursor::new(SourceOffset(0), Token::new_ident(false, false, true, 0, 6));
		let sc = SourceCursor::from(c, r"\72gb(");
		assert_eq!(format!("{}", sc), r"\72gb(");
		assert_eq!(format!("{}", sc.compact()), "rgb(");
	}

	#[test]
	fn test_compact_number() {
		let c = Cursor::new(SourceOffset(0), Token::new_number(true, false, 3, 0.8));
		let sc = SourceCursor::from(c, r"0.8");
		assert_eq!(format!("{}", sc), r"0.8");
		assert_eq!(format!("{}", sc.compact()), ".8");

		let c = Cursor::new(SourceOffset(0), Token::new_number(false, false, 3, 1.0));
		let sc = SourceCursor::from(c, r"001");
		assert_eq!(format!("{}", sc), r"001");
		assert_eq!(format!("{}", sc.compact()), "1");

		let c = Cursor::new(SourceOffset(0), Token::new_number(true, true, 8, 1.0));
		let sc = SourceCursor::from(c, r"+1.00000");
		assert_eq!(format!("{}", sc), r"+1.00000");
		assert_eq!(format!("{}", sc.compact()), "1");

		let c = Cursor::new(SourceOffset(0), Token::new_number(true, true, 8, 1.0).with_sign_required());
		let sc = SourceCursor::from(c, r"+1.00000");
		assert_eq!(format!("{}", sc), r"+1.00000");
		assert_eq!(format!("{}", sc.compact()), "+1");

		let c = Cursor::new(SourceOffset(0), Token::new_number(true, false, 4, 0.01));
		let sc = SourceCursor::from(c, r"0.01");
		assert_eq!(format!("{}", sc), r"0.01");
		assert_eq!(format!("{}", sc.compact()), ".01");

		let c = Cursor::new(SourceOffset(0), Token::new_number(true, false, 5, -0.01));
		let sc = SourceCursor::from(c, r"-0.01");
		assert_eq!(format!("{}", sc), r"-0.01");
		assert_eq!(format!("{}", sc.compact()), "-.01");

		let c = Cursor::new(SourceOffset(0), Token::new_number(true, false, 4, 0.06));
		let sc = SourceCursor::from(c, r"0.06");
		assert_eq!(format!("{}", sc), r"0.06");
		assert_eq!(format!("{}", sc.compact()), ".06");
	}

	#[test]
	fn test_compact_number_notation() {
		let compact = |token: Token, source: &str| {
			format!("{}", SourceCursor::from(Cursor::new(SourceOffset(0), token), source).compact())
		};
		let float = |source: &str, value| Token::new_number(true, source.starts_with('-'), source.len() as u32, value);
		let int = |source: &str, value| Token::new_number(false, source.starts_with('-'), source.len() as u32, value);
		assert_eq!(compact(int("100", 100.0), "100"), "100");
		assert_eq!(compact(int("1000", 1000.0), "1000"), "1e3");
		assert_eq!(compact(float("0.001", 0.001), "0.001"), ".001");
		assert_eq!(compact(float("0.0001", 0.0001), "0.0001"), "1e-4");
		assert_eq!(compact(float("-0.00012", -0.00012), "-0.00012"), "-12e-5");
		assert_eq!(compact(float("1.5e3", 1500.0), "1.5e3"), "1500");
		assert_eq!(compact(float("12.50", 12.5), "12.50"), "12.5");
		assert_eq!(compact(int("-0", -0.0), "-0"), "-0");
		assert_eq!(compact(int("1000", 1000.0).with_numeric_type_required(), "1000"), "1000");
		assert_eq!(compact(float("1.0", 1.0).with_numeric_type_required(), "1.0"), "1.0");
		assert_eq!(compact(float("0.50", 0.5).with_numeric_type_required(), "0.50"), ".5");
		assert_eq!(compact(float("1000.0", 1000.0).with_numeric_type_required(), "1000.0"), "1e3");
	}

	#[test]
	fn scaled_numbers_require_exact_products() {
		let matches = |source: &str, number: &str| {
			let token = Token::new_number(true, source.starts_with('-'), source.len() as u32, source.parse().unwrap());
			SourceCursor::from(Cursor::new(SourceOffset(0), token), source).eq_scaled_number(4, 3, number)
		};
		assert!(matches("-001.50e+2", "-200"));
		assert!(matches("-0", "0"));
		assert!(!matches("-1.5", "2"));
		assert!(!matches("1e-45", "0"));
		assert!(!matches("18446744073709551615", "24595658764946068820"));
		assert!(!matches("1e9223372036854775807", "1e9223372036854775807"));
		assert!(!matches("1.5e-9223372036854775808", "2e-9223372036854775808"));
	}

	#[test]
	fn decimal_source_digits_match_shortest_float() {
		let mut sources = std::vec::Vec::new();
		for significand in (0..=99_999_999u32).step_by(99_991).chain((0..=999_999).step_by(997)).chain(0..=1200) {
			let digits = significand.to_string();
			for point in 0..=digits.len() {
				let (int_digits, frac_digits) = digits.split_at(point);
				for (lead, trail) in [("", ""), ("0", ""), ("", "0"), ("00", "000"), ("0.000", "")] {
					let source = if lead.contains('.') {
						format!("{int_digits}{lead}{frac_digits}{trail}")
					} else {
						format!("{lead}{int_digits}.{frac_digits}{trail}")
					};
					if !source.ends_with('.') {
						sources.push(source);
					}
				}
			}
		}
		for source in sources {
			let value: f32 = source.parse().unwrap();
			let token = Token::new_number(true, false, source.len() as u32, value);
			let cursor = SourceCursor::from(Cursor::new(SourceOffset(0), token), &source);
			let mut buf = crate::small_str_buf::SmallStrBuf::new();
			let Some(number) = cursor.compact_number(&mut buf) else { continue };
			let scientific = format!("{value:e}");
			let (mantissa, exponent) = scientific.split_once('e').unwrap();
			let (int_digits, frac_digits) = mantissa.split_once('.').unwrap_or((mantissa, ""));
			let expected_exponent = exponent.parse::<i32>().unwrap() - frac_digits.len() as i32;
			assert_eq!(
				(number.digits, number.exponent),
				(format!("{int_digits}{frac_digits}").as_str(), expected_exponent),
				"{source}"
			);
		}
	}

	#[test]
	fn test_compact_dimension() {
		let c = Cursor::new(SourceOffset(0), Token::new_dimension(true, false, 4, 4, 0.8, 0));
		let sc = SourceCursor::from(c, r"+0.8\70x");
		assert_eq!(format!("{}", sc), r"+0.8\70x");
		assert_eq!(format!("{}", sc.compact()), ".8px");
	}

	#[test]
	fn test_compact_large_integer_uses_source_digits() {
		let compact = |has_sign, source: &str, value| {
			let token = Token::new_number(false, has_sign, source.len() as u32, value);
			format!("{}", SourceCursor::from(Cursor::new(SourceOffset(0), token), source).compact())
		};
		assert_eq!(compact(false, "96000000", 96000000.0), "96e6");
		assert_eq!(compact(true, "-300000000000000000000000000000", -3e29), "-3e29");
		assert_eq!(compact(true, "+0001000000000000", 1e12), "1e12");
		assert_eq!(compact(false, "16777217", 16777216.0), "16777217");
		assert_eq!(compact(false, "123456789", 123456792.0), "123456789");
		assert_eq!(compact(true, "+00016777217", 16777216.0), "16777217");
		assert_eq!(compact(true, "-0000123456789", -123456792.0), "-123456789");
		let anb = Token::new_dimension(false, false, 9, 1, 1e8, 0).with_numeric_type_required();
		assert_eq!(
			format!("{}", SourceCursor::from(Cursor::new(SourceOffset(0), anb), "100000000n").compact()),
			"100000000n"
		);
	}

	#[test]
	fn test_compact_whitespace() {
		let c = Cursor::new(SourceOffset(0), Token::new_whitespace(Whitespace::Space, 3));
		let sc = SourceCursor::from(c, "   ");
		assert_eq!(format!("{}", sc), r"   ");
		assert_eq!(format!("{}", sc.compact()), " ");

		let c = Cursor::new(SourceOffset(0), Token::new_whitespace(Whitespace::Space, 7));
		let sc = SourceCursor::from(c, r"   \n\r");
		assert_eq!(format!("{}", sc), r"   \n\r");
		assert_eq!(format!("{}", sc.compact()), " ");
	}

	#[test]
	fn test_can_be_compacted_whitespace() {
		let c = Cursor::new(SourceOffset(0), Token::new_whitespace(Whitespace::Space, 1));
		assert!(!SourceCursor::from(c, " ").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_whitespace(Whitespace::Space, 3));
		assert!(SourceCursor::from(c, "   ").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_whitespace(Whitespace::Newline, 2));
		assert!(SourceCursor::from(c, "\n\n").may_compact());
	}

	#[test]
	fn test_can_be_compacted_ident() {
		let c = Cursor::new(SourceOffset(0), Token::new_ident(false, false, false, 0, 3));
		assert!(!SourceCursor::from(c, "foo").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_ident(false, false, true, 0, 5));
		assert!(SourceCursor::from(c, r"\66oo").may_compact());
	}

	#[test]
	fn test_can_be_compacted_number() {
		let c = Cursor::new(SourceOffset(0), Token::new_number(true, false, 3, 0.8));
		assert!(SourceCursor::from(c, "0.8").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_number(true, false, 4, -0.5));
		assert!(SourceCursor::from(c, "-0.5").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_number(false, false, 1, 1.0));
		assert!(!SourceCursor::from(c, "1").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_number(false, false, 3, 1.0));
		assert!(SourceCursor::from(c, "001").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_number(false, false, 2, 1.0));
		assert!(SourceCursor::from(c, "+1").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_number(true, false, 3, 1.0));
		assert!(SourceCursor::from(c, "1.0").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_number(false, false, 8, 16777216.0));
		assert!(!SourceCursor::from(c, "16777217").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_number(false, false, 40, f32::INFINITY));
		assert!(SourceCursor::from(c, "0004000000000000000000000000000000000000").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_number(false, true, 9, 16777216.0));
		assert!(SourceCursor::from(c, "+16777217").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_number(true, false, 10, 16777216.0));
		assert!(!SourceCursor::from(c, "16777217.0").may_compact());
	}

	#[test]
	fn test_can_be_compacted_dimension() {
		let c = Cursor::new(SourceOffset(0), Token::new_dimension(true, true, 4, 4, 0.8, 0));
		assert!(SourceCursor::from(c, r"+0.8\70x").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_dimension(false, false, 1, 2, 1.0, 0));
		assert!(!SourceCursor::from(c, "1px").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_dimension(false, false, 2, 2, 1.0, 0));
		assert!(SourceCursor::from(c, "01px").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_dimension(false, false, 2, 2, 1.0, 0));
		assert!(SourceCursor::from(c, "+1px").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_dimension(true, false, 3, 2, 0.5, 0));
		assert!(SourceCursor::from(c, "0.5px").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_dimension(true, false, 2, 2, 0.5, 0));
		assert!(!SourceCursor::from(c, ".5px").may_compact());

		let c = Cursor::new(SourceOffset(0), Token::new_dimension(false, false, 1, 4, 1.0, 0));
		assert!(SourceCursor::from(c, r"1\70x").may_compact());
	}

	#[test]
	fn test_compact_url() {
		let c = Cursor::new(SourceOffset(0), Token::new_url(true, true, false, 7, 1, 15));
		let sc = SourceCursor::from(c, "url(   foo.png)");
		assert_eq!(format!("{}", sc), "url(   foo.png)");
		assert_eq!(format!("{}", sc.compact()), "url(foo.png)");

		let c = Cursor::new(SourceOffset(0), Token::new_url(true, false, false, 4, 4, 15));
		let sc = SourceCursor::from(c, "url(foo.png   )");
		assert_eq!(format!("{}", sc), "url(foo.png   )");
		assert_eq!(format!("{}", sc.compact()), "url(foo.png)");

		let c = Cursor::new(SourceOffset(0), Token::new_url(true, true, false, 6, 3, 16));
		let sc = SourceCursor::from(c, "url(  foo.png  )");
		assert_eq!(format!("{}", sc), "url(  foo.png  )");
		assert_eq!(format!("{}", sc.compact()), "url(foo.png)");

		let c = Cursor::new(SourceOffset(0), Token::new_url(false, false, false, 4, 0, 11));
		let sc = SourceCursor::from(c, "url(foo.png");
		assert_eq!(format!("{}", sc), "url(foo.png");
		assert_eq!(format!("{}", sc.compact()), "url(foo.png");
	}

	#[test]
	fn test_compact_string_with_escapes() {
		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, true, 7));
		let sc = SourceCursor::from(c, r#""\66oo""#);
		assert_eq!(format!("{}", sc), r#""\66oo""#);
		assert_eq!(format!("{}", sc.compact()), r#""foo""#);

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Single, true, true, 8));
		let sc = SourceCursor::from(c, r"'\62 ar'");
		assert_eq!(format!("{}", sc), r"'\62 ar'");
		assert_eq!(format!("{}", sc.compact()), "'bar'");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, true, 11));
		let sc = SourceCursor::from(c, r#""\68\65llo""#);
		assert_eq!(format!("{}", sc), r#""\68\65llo""#);
		assert_eq!(format!("{}", sc.compact()), r#""hello""#);

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, true, 5));
		let sc = SourceCursor::from(c, "\"\0oo\"");
		assert_eq!(format!("{}", sc.compact()), "\"\u{FFFD}oo\"");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, true, 6));
		let sc = SourceCursor::from(c, "\"\x5c0oo\"");
		assert_eq!(format!("{}", sc.compact()), "\"\u{FFFD}oo\"");
	}

	#[test]
	fn test_compact_string_line_continuation() {
		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Single, true, true, 6));
		let sc = SourceCursor::from(c, "'a\\\nb'");
		assert_eq!(format!("{}", sc), "'a\\\nb'");
		assert_eq!(format!("{}", sc.compact()), "'ab'");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Single, true, true, 7));
		let sc = SourceCursor::from(c, "'a\\\r\nb'");
		assert_eq!(format!("{}", sc.compact()), "'ab'");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Single, true, true, 7));
		let sc = SourceCursor::from(c, "'a\\a b'");
		assert_eq!(format!("{}", sc.compact()), "'a\\a b'");
	}

	#[test]
	fn test_compact_ident_reencodes_invalid_unescaped() {
		let c = Cursor::new(SourceOffset(0), Token::new_ident(false, false, true, 0, 5));
		let sc = SourceCursor::from(c, r"\66oo");
		assert_eq!(format!("{}", sc.compact()), "foo");

		let c = Cursor::new(SourceOffset(0), Token::new_ident(false, false, true, 0, 6));
		let sc = SourceCursor::from(c, r"a\20 b");
		let compacted = format!("{}", sc.compact());
		assert_eq!(compacted, "a\\ b");

		let c = Cursor::new(SourceOffset(0), Token::new_ident(false, false, true, 0, 3));
		let sc = SourceCursor::from(c, "a\\!");
		let compacted = format!("{}", sc.compact());
		assert_eq!(compacted, "a\\!");

		let c = Cursor::new(SourceOffset(0), Token::new_ident(false, false, true, 0, 5));
		let sc = SourceCursor::from(c, r"b\61r");
		assert_eq!(format!("{}", sc.compact()), "bar");

		let c = Cursor::new(SourceOffset(0), Token::new_ident(false, false, true, 0, 6));
		let sc = SourceCursor::from(c, r"\31 23");
		assert_eq!(format!("{}", sc.compact()), r"\31 23");

		let c = Cursor::new(SourceOffset(0), Token::new_ident(false, false, true, 0, 8));
		let sc = SourceCursor::from(c, r"\31 \41 ");
		assert_eq!(format!("{}", sc.compact()), r"\31 A");

		let c = Cursor::new(SourceOffset(0), Token::new_ident(false, false, true, 0, 9));
		let sc = SourceCursor::from(c, r"\66\6f\6f");
		assert_eq!(format!("{}", sc.compact()), "foo");
	}

	#[test]
	fn test_compact_ident_keeps_escaped_leading_dash_that_would_not_start_an_ident() {
		let compact = |source: &str| {
			let cursor = Cursor::new(SourceOffset(0), Token::new_ident(false, false, true, 0, source.len() as u32));
			format!("{}", SourceCursor::from(cursor, source).compact())
		};
		assert_eq!(compact(r"\-"), r"\-");
		assert_eq!(compact(r"\-1"), r"\-1");
		assert_eq!(compact(r"\-a"), "-a");
		assert_eq!(compact(r"\--"), "--");
		assert_eq!(compact(r"\-\31 "), r"-\31 ");
	}

	#[test]
	fn test_compact_dimension_escapes_unit_that_would_lex_as_exponent() {
		let compact = |source: &str| {
			let mut lexer = crate::Lexer::new(&crate::EmptyAtomSet::ATOMS, source);
			let token = lexer.advance();
			let cursor = Cursor::new(SourceOffset(0), token);
			format!("{}", SourceCursor::from(cursor, &source[..token.len() as usize]).compact())
		};
		assert_eq!(compact("1E1e3"), "1e1e3");
		assert_eq!(compact("1e-1e3"), "1e-1e3");
		assert_eq!(compact(r"1E-\31"), "1e0E-1");
		assert_eq!(compact(r"100\65 3"), "1e2e3");
		assert_eq!(compact(r"1000.0\65 3"), "1e3e3");
		assert_eq!(compact("1e30e3"), "1e30e3");
		assert_eq!(compact(r"100000000.5\65 3"), "100000000.5e0e3");
		assert_eq!(compact(r"1e\+3"), r"1e\+3");
		assert_eq!(compact("1e1em"), "10em");
		assert_eq!(compact("1e1e-x"), "10e-x");
	}

	#[test]
	fn test_compact_ident_verbatim_escapes_match_decoded_path() {
		for byte in 1u8..0x80 {
			let ch = byte as char;
			for template in ["\\$a", "a\\$", "-\\$a", "@a\\$b", "#\\$a", "a\\$b(", "1px\\$", "a\\$\\\\b"] {
				let source = template.replace('$', &ch.to_string());
				let mut lexer = crate::Lexer::new(&crate::EmptyAtomSet::ATOMS, &source);
				let token = lexer.advance();
				if !token.contains_escape_chars() {
					continue;
				}
				let cursor = SourceCursor::from(Cursor::new(SourceOffset(0), token), &source[..token.len() as usize]);
				let content = cursor.content_slice();
				if !escapes_are_verbatim(content.as_bytes()) {
					continue;
				}
				let mut decoded = String::new();
				cursor.fmt_escaped_ident_chars(&mut decoded, false).unwrap();
				assert_eq!(decoded, content, "{source:?}");
			}
		}
	}

	#[test]
	fn test_compact_string_escapes_literal_quotes_after_requoting() {
		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Single, true, false, 5));
		let sc = SourceCursor::from(c, "'a\"b'");
		assert_eq!(sc.fewest_escapes_quotes(), QuoteStyle::Single);
		assert_eq!(format!("{}", sc.with_quotes(QuoteStyle::Double).compact()), "\"a\\\"b\"");
		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, false, 5));
		assert_eq!(SourceCursor::from(c, "\"a'b\"").fewest_escapes_quotes(), QuoteStyle::Double);
	}

	#[test]
	fn test_compact_string_reencodes_special_chars() {
		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, true, 7));
		let sc = SourceCursor::from(c, "\"\\22 x\"");
		let compacted = format!("{}", sc.compact());
		assert_eq!(compacted, "\"\\\"x\"");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, true, 7));
		let sc = SourceCursor::from(c, "\"\\22 a\"");
		let compacted = format!("{}", sc.compact());
		assert_eq!(compacted, "\"\\\"a\"");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Single, true, true, 7));
		let sc = SourceCursor::from(c, "'\\27 x'");
		let compacted = format!("{}", sc.compact());
		assert_eq!(compacted, "'\\'x'");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, true, 7));
		let sc = SourceCursor::from(c, "\"\\5c x\"");
		let compacted = format!("{}", sc.compact());
		assert_eq!(compacted, "\"\\5cx\"");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, true, 7));
		let sc = SourceCursor::from(c, "\"\\5c a\"");
		let compacted = format!("{}", sc.compact());
		assert_eq!(compacted, "\"\\5c a\"");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, true, 9));
		let sc = SourceCursor::from(c, "\"\\5c \\41\"");
		assert_eq!(format!("{}", sc.compact()), "\"\\5c A\"");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, true, 6));
		let sc = SourceCursor::from(c, "\"\\a x\"");
		let compacted = format!("{}", sc.compact());
		assert_eq!(compacted, "\"\\ax\"");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, true, 6));
		let sc = SourceCursor::from(c, "\"\\a b\"");
		let compacted = format!("{}", sc.compact());
		assert_eq!(compacted, "\"\\a b\"");

		let c = Cursor::new(SourceOffset(0), Token::new_string(QuoteStyle::Double, true, true, 7));
		let sc = SourceCursor::from(c, "\"\\66oo\"");
		assert_eq!(format!("{}", sc.compact()), "\"foo\"");
	}
}
