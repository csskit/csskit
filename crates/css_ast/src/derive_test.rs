use crate::CssAtomSet;
use css_lexer::Lexer;
use css_parse::{Arena, Parser, T};
use csskit_derives::Parse;

#[derive(Parse)]
enum PartiallyExtended {
	Number(T![Number]),
	#[parse(all_must_occur)]
	NumberXY(T![Number], #[atom(CssAtomSet::X)] T![Ident], #[atom(CssAtomSet::Y)] T![Ident]),
}

#[test]
fn ordered_variant_rewinds_partial_all_must_occur_extension() {
	let alloc = Arena::default();
	let parse = |source_text: &'static str| {
		let lexer = Lexer::new(&CssAtomSet::ATOMS, source_text);
		let mut parser = Parser::new(&alloc, source_text, lexer);
		let extension = match parser.parse::<PartiallyExtended>().unwrap() {
			PartiallyExtended::Number(number) => (number.value(), None),
			PartiallyExtended::NumberXY(number, x, y) => {
				let atom = |ident| parser.to_atom::<CssAtomSet>(parser.cursor(ident));
				(number.value(), Some((atom(x), atom(y))))
			}
		};
		(extension, parser.to_atom::<CssAtomSet>(parser.peek_n(1)))
	};
	let extended = Some((CssAtomSet::X, CssAtomSet::Y));
	assert_eq!(parse("3 x y"), ((3.0, extended), CssAtomSet::_None));
	assert_eq!(parse("3 y x"), ((3.0, extended), CssAtomSet::_None));
	assert_eq!(parse("3 x"), ((3.0, None), CssAtomSet::X));
	assert_eq!(parse("3 y z"), ((3.0, None), CssAtomSet::Y));
}
