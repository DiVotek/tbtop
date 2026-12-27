/**
 * Regression: a dependent select's create mini-form posted without its
 * parents' values, so Select::creatable()'s closure could not set the parent
 * (relation()->creatable() already got them). Both share bindCreateDeps now.
 */
import { describe, expect, test } from "bun:test";
import { bindCreateDeps } from "./createAffordance";
import type { DependencyState } from "./fieldDependencies";
import type { SelectCreateConfig } from "./selectShared";

const dep = (deps: DependencyState["deps"]): DependencyState => ({
	hasDeps: true,
	deps,
	depsKey: JSON.stringify(deps),
	initialDepsKey: "",
	ready: true,
	disabledByParent: false,
});

describe("bindCreateDeps", () => {
	test("the create post carries the parents' values", async () => {
		const seen: unknown[] = [];
		const create: SelectCreateConfig = {
			fields: [],
			post: async (_ctx, data, deps) => {
				seen.push({ data, deps });
				return { value: "1", label: "One" };
			},
		};
		const bound = bindCreateDeps({ create }, dep({ brand: "7", tags: ["a"] }));
		await bound.create?.post({}, { name: "X" });
		expect(seen).toEqual([{ data: { name: "X" }, deps: { brand: "7", tags: ["a"] } }]);
	});

	test("a field without dependsOn keeps its post", () => {
		const create: SelectCreateConfig = {
			fields: [],
			post: async () => ({ value: "", label: "" }),
		};
		const opts = { create };
		expect(bindCreateDeps(opts, { ...dep({}), hasDeps: false })).toBe(opts);
	});
});
