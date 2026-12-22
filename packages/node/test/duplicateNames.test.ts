import { describe, expect, test } from "bun:test";
import { DeleteAction, ExportAction, S } from "../src/dsl";

const noop = () => undefined;

function twoTablesWithDelete(s: S, second = "delete"): void {
	s.table("posts").rowActions([DeleteAction.make(s, noop)]);
	s.table("pages").rowActions([DeleteAction.make(s, noop, { name: second })]);
}

describe("duplicate names on one page (#489)", () => {
	test("two tables with a same-named DeleteAction fail the build", () => {
		const s = new S();
		twoTablesWithDelete(s);
		expect(() => s.assertUniqueNames()).toThrow('Duplicate action name "delete" on one page');
	});

	test("distinct names resolve to their own handlers", () => {
		const s = new S();
		twoTablesWithDelete(s, "delete-page");
		s.assertUniqueNames();
		expect(s.reachableAction("delete")).not.toBe(s.reachableAction("delete-page"));
		expect(s.reachableAction("delete-page")?.name).toBe("delete-page");
	});

	test.each([
		["form", (s: S) => s.form("edit", [])],
		["table", (s: S) => s.table("posts")],
		["chart", (s: S) => s.chart("views", "bar")],
		["stat", (s: S) => s.stat("Posts")],
	])("a duplicate %s name fails the build", (kind, register) => {
		const s = new S();
		register(s);
		register(s);
		expect(() => s.assertUniqueNames()).toThrow(`Duplicate ${kind} name`);
	});

	test("client-only actions may repeat", () => {
		const s = new S();
		s.action("cancel").url("/admin/posts");
		s.action("cancel").url("/admin/posts");
		s.action("save").submit();
		s.action("save").submit();
		ExportAction.make(s);
		ExportAction.make(s, { filename: "selected" });
		s.assertUniqueNames();
		expect(s.reachableAction("save")).not.toBeNull();
	});

	test("a when(false) entry neither clashes nor shadows the included one", () => {
		const s = new S();
		const included = s.table("posts");
		s.table("posts").when(false);
		s.assertUniqueNames();
		expect(s.reachableTable("posts")).toBe(included);
		expect(s.collectedTables().get("posts")).toBe(included);

		const later = new S();
		later.table("posts").when(false);
		const second = later.table("posts");
		expect(later.reachableTable("posts")).toBe(second);
	});
});
