/**
 * Regression: a date's minDate()/maxDate() and a daterange's from <= to were
 * enforced by the picker alone (RuleWalkerTemporalBoundsTest.php).
 */
import { describe, expect, test } from "bun:test";
import { S } from "../src";
import { collectRules } from "../src/dsl/ruleWalker";
import { validate } from "../src/server/validation/validator";

const s = new S();

async function errors(fields: unknown[], data: Record<string, unknown>) {
	const rules = collectRules(fields);
	const result = await validate(data, rules, {});
	return result.ok ? {} : result.errors;
}

describe("temporal bounds on the server", () => {
	test("a bounded date gets after_or_equal/before_or_equal and stays nullable", () => {
		const rules = collectRules([s.date("day").minDate("2026-01-01").maxDate("2026-12-31")]);
		expect(rules).toEqual({
			day: ["nullable", "after_or_equal:2026-01-01", "before_or_equal:2026-12-31"],
		});
	});

	test("a date outside its bounds fails, inside or empty passes", async () => {
		const field = () => [s.date("day").minDate("2026-01-01").maxDate("2026-12-31")];
		expect(await errors(field(), { day: "2025-12-31" })).toEqual({
			day: ["The day field must be a date after or equal to 2026-01-01."],
		});
		expect(Object.keys(await errors(field(), { day: "2027-01-01" }))).toEqual(["day"]);
		expect(await errors(field(), { day: "2026-06-01" })).toEqual({});
		expect(await errors(field(), { day: null })).toEqual({});
	});

	test("a daterange whose end comes before its start fails", async () => {
		const field = () => [s.daterange("period")];
		expect(await errors(field(), { period: { from: "2026-12-05", to: "2026-12-01" } })).toEqual(
			{
				period: ["The period field must be a date after or equal to 2026-12-05."],
			},
		);
		expect(await errors(field(), { period: { from: "2026-12-01", to: "2026-12-05" } })).toEqual(
			{},
		);
		expect(await errors(field(), { period: { from: "2026-12-01", to: null } })).toEqual({});
		expect(await errors(field(), { period: null })).toEqual({});
	});
});
