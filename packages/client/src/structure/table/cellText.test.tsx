import { describe, expect, test } from "bun:test";
import type { TableColumn } from "../types";
import { cellText, formatColumnValue } from "./columnValueFormat";

describe("cellText", () => {
	test("an object column shows JSON, not [object Object]", () => {
		const col = { name: "title" } as TableColumn;
		expect(formatColumnValue(col, { en: "Hello", uk: "Привіт" })).toBe(
			'{"en":"Hello","uk":"Привіт"}',
		);
	});

	test("a list joins its items", () => {
		expect(cellText(["a", "b", null, 3])).toBe("a, b, 3");
		expect(cellText([{ id: 1 }])).toBe('{"id":1}');
	});

	test("scalars and empty values stay as before", () => {
		expect(cellText("x")).toBe("x");
		expect(cellText(0)).toBe("0");
		expect(cellText(false)).toBe("false");
		expect(cellText(null)).toBe("");
		expect(cellText(undefined)).toBe("");
	});
});
