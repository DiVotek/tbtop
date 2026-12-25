import { describe, expect, test } from "bun:test";
import type { StructureNode } from "../structure/types";
import { bindAutosave } from "./bindAutosave";

function node(kind: string, options: Record<string, unknown>, name?: string): StructureNode {
	return { kind, options, meta: {}, ...(name ? { name } : {}) } as StructureNode;
}

describe("bindAutosave", () => {
	test("no autosave option, no binding", () => {
		expect(bindAutosave(node("form", { children: [] }, "f"), "/admin/x")).toBeUndefined();
	});

	test("writes back only keys no node renders, named containers included", () => {
		const form = node(
			"form",
			{
				autosave: { action: "saveDraft", idle: 10, max: 60 },
				children: [
					node("section", { children: [node("text", {}, "title")] }),
					node("group", { children: [node("text", {}, "intro")] }, "meta"),
				],
			},
			"f",
		);
		const bound = bindAutosave(form, "/admin/pages/1");
		expect(bound?.endpoint).toBe("/admin/pages/1/actions/saveDraft");
		expect(bound?.writable("title")).toBe(false);
		expect(bound?.writable("intro")).toBe(false);
		expect(bound?.writable("meta")).toBe(false);
		expect(bound?.writable("lock_version")).toBe(true);
	});
});
