import { describe, expect, test } from "bun:test";
import { assertRichtextDocument } from "../src/server/mcp/richtext";

const el = (type: string, children: unknown[], extra: Record<string, unknown> = {}) => ({
	type,
	children,
	format: "",
	indent: 0,
	direction: null,
	version: 1,
	...extra,
});
const text = { type: "text", text: "Hi", format: 0, detail: 0, mode: "normal", style: "" };
const doc = (...children: unknown[]) => ({ root: el("root", children) });

describe("assertRichtextDocument", () => {
	test("accepts a table, a divider and an aligned paragraph", () => {
		const cell = el("tablecell", [el("paragraph", [text])], { headerState: 1 });
		const value = doc(
			el("paragraph", [text], { format: "center" }),
			{ type: "horizontalrule", version: 1 },
			el("table", [el("tablerow", [cell, cell])]),
		);
		expect(() => assertRichtextDocument("body", value)).not.toThrow();
	});

	test("refuses a table cell without its header state", () => {
		const value = doc(el("table", [el("tablerow", [el("tablecell", [])])]));
		expect(() => assertRichtextDocument("body", value)).toThrow(
			'body: richtext node "tablecell" at root.children[0].children[0].children[0] needs headerState.',
		);
	});

	test("refuses a node the editor does not register", () => {
		expect(() => assertRichtextDocument("body", doc({ type: "mention" }))).toThrow(
			'unknown richtext node "mention" at root.children[0]',
		);
	});
});
