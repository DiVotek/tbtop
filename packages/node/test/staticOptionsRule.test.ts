import { describe, expect, test } from "bun:test";
import { collectRules, S, validate } from "../src";

const s = new S();
const opts = [
	{ value: "draft", label: "Draft" },
	{ value: "published", label: "Published", disabled: true },
];

describe("static options imply an in rule (StaticOptionsRule.php)", () => {
	test("select, radio and single toggle buttons get in on their key", () => {
		expect(
			collectRules([
				s.select("status").options(opts),
				s.radio("kind").options(opts).required(),
				s.togglebuttons("mode").options(opts).rules("string"),
			]),
		).toEqual({
			status: ["nullable", 'in:"draft","published"'],
			kind: ["required", 'in:"draft","published"'],
			mode: ["string", "nullable", 'in:"draft","published"'],
		});
	});

	test("list fields check each element under key.*", () => {
		expect(
			collectRules([
				s.checkboxlist("tags").options(opts),
				s.select("labels").multiple().options(opts).rules("required"),
				s.togglebuttons("modes").multiple().options(opts).rules("max:2"),
			]),
		).toEqual({
			tags: ["array", "nullable"],
			"tags.*": ['in:"draft","published"'],
			labels: ["array", "required"],
			"labels.*": ['in:"draft","published"'],
			modes: ["array", "max:2", "nullable"],
			"modes.*": ['in:"draft","published"'],
		});
	});

	test("open option sources, allowAnyValue() and an own in rule get none", () => {
		expect(
			collectRules([
				s.select("author").query(() => []),
				s
					.select("tag")
					.options(opts)
					.creatable([s.text("name")], () => ({ value: "x", label: "x" })),
				s.select("role").options(opts).rules("in:draft"),
				s.select("empty"),
				s.checkboxlist("bare"),
				s.checkboxlist("plain").rules("max:3"),
				s.radio("legacy").options(opts).allowAnyValue(),
			]),
		).toEqual({
			author: ["nullable"],
			tag: ["nullable"],
			role: ["in:draft"],
			empty: ["nullable"],
			bare: ["nullable"],
			plain: ["max:3"],
			legacy: ["nullable"],
		});
	});

	test("a value outside the options is refused, an empty one is not", async () => {
		const rules = collectRules([
			s.select("status").options(opts).requiredIf("other", "=", "x"),
			s.checkboxlist("tags").options(opts),
		]);
		expect((await validate({ status: "hacked", tags: ["draft"] }, rules)).ok).toBe(false);
		expect((await validate({ status: "draft", tags: ["draft", "nope"] }, rules)).ok).toBe(
			false,
		);
		expect((await validate({ status: "draft", tags: "draft" }, rules)).ok).toBe(false);
		expect((await validate({ status: null, tags: null }, rules)).ok).toBe(true);
		expect((await validate({ other: "x", status: null, tags: null }, rules)).ok).toBe(false);
		expect((await validate({ status: "published", tags: ["published"] }, rules)).ok).toBe(true);
	});

	test("a quote or comma in a value survives the rule string", async () => {
		const rules = collectRules([s.select("q").options([{ value: 'a,"b"', label: "x" }])]);
		expect((await validate({ q: 'a,"b"' }, rules)).ok).toBe(true);
		expect((await validate({ q: "a" }, rules)).ok).toBe(false);
	});
});
