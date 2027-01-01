import assert from "node:assert/strict";
import { test } from "node:test";
import { format, lex, minify, parse, parseErrorReport } from "../bundle.js";

test("minify shrinks a stylesheet", () => {
	assert.equal(minify("a { color : red }"), "a{color:red}");
});

test("parse returns an AST with resolvable token IDs", () => {
	const source = ".é{color:red}";
	const result = parse(source);
	const { name } = result.ast.rules[0].rule.block.declarations[0];
	const { offset, len } = result.tokens[(name >>> 4) - 1];
	const bytes = new TextEncoder().encode(source);
	assert.equal(new TextDecoder().decode(bytes.subarray(offset, offset + len)), "color");
	assert.deepEqual(result.diagnostics, []);
});

test("parse returns a resolvable zero-width recovered closer", () => {
	const source = "a{color:red";
	const { ast, tokens, diagnostics } = parse(source);
	const id = ast.rules[0].rule.block.close_curly;
	assert.deepEqual(tokens[(id >>> 4) - 1], { kind: "BadRightCurly", offset: source.length, len: 0 });
	assert.equal(diagnostics.length, 1);
});

test("lex, format and parseErrorReport are reachable", () => {
	assert.ok(lex("a{}"));
	assert.equal(typeof format("a{color:red}"), "string");
	assert.equal(typeof parseErrorReport("!!bad"), "string");
});
