import { describe, expect, test } from "bun:test";
import { collectRules, runWithContext, S, validate } from "../src";

/**
 * The client submits null for a list it emptied (last file removed, dependent
 * reset) and for a record whose JSON column is NULL; that must save unless a
 * rule demands a value.
 */
const rulesOf = (build: (s: S) => Parameters<typeof collectRules>[0]) =>
	runWithContext({ contentLocales: ["en", "uk"], defaultContentLocale: "en" }, () =>
		collectRules(build(new S())),
	);

describe("empty list values", () => {
	test("null passes a list field without static options", async () => {
		const rules = rulesOf((s) => [
			s
				.select("tags")
				.multiple()
				.query(() => []),
			s.select("flags").multiple(),
			s.upload("gallery").multiple(),
		]);
		const result = await validate({ tags: null, flags: null, gallery: null }, rules);
		expect(result.ok).toBe(true);
	});

	test("null still fails a required list field", async () => {
		const rules = rulesOf((s) => [
			s
				.select("tags")
				.multiple()
				.query(() => [])
				.required(),
			s.upload("gallery").multiple().required(),
		]);
		const result = await validate({ tags: null, gallery: null }, rules);
		expect(result.ok ? [] : Object.keys(result.errors).sort()).toEqual(["gallery", "tags"]);
	});
});
