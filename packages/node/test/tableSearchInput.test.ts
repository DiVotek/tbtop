import { describe, expect, test } from "bun:test";
import { Column, S } from "../src";

function options(table: { toJSON(): unknown }): Record<string, unknown> {
	return (JSON.parse(JSON.stringify(table)) as { options: Record<string, unknown> }).options;
}

describe("table search input on the wire", () => {
	test("a column-level searchable() ships in options.searchable", () => {
		const table = new S()
			.table("posts")
			.columns([Column.make("title").searchable(), Column.make("status")]);
		expect(options(table).searchable).toEqual(["title"]);
	});

	test("the table-level list unions with searchable columns", () => {
		const table = new S()
			.table("posts")
			.columns([Column.make("title"), Column.make("slug").searchable()])
			.searchable(["title"]);
		expect(options(table).searchable).toEqual(["title", "slug"]);
	});

	test("nothing searchable leaves options.searchable out", () => {
		const table = new S().table("posts").columns([Column.make("title")]);
		expect(options(table)).not.toHaveProperty("searchable");
	});
});
