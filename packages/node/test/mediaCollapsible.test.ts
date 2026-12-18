import { describe, expect, test } from "bun:test";
import { S } from "../src";

const options = (field: unknown) =>
	(JSON.parse(JSON.stringify(field)) as { options: Record<string, unknown> }).options;

describe("MediaPicker collapse", () => {
	test("collapsible() and collapsed() ship as options", () => {
		const s = new S();
		const open = options(s.media("gallery").multiple().collapsible());
		expect(open.collapsible).toBe(true);
		expect(open.collapsed).toBeUndefined();
		expect(options(s.media("gallery").multiple().collapsed()).collapsed).toBe(true);
	});
});
