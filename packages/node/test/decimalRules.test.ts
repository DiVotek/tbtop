import { describe, expect, test } from "bun:test";
import { validate } from "../src";

const errorsOf = async (data: unknown, rules: Record<string, string[]>) => {
	const result = await validate(data, rules);
	return result.ok ? {} : result.errors;
};

describe("multiple_of compares exact decimals, like Laravel's BigDecimal", () => {
	test("19.99 is a multiple of 0.01, as a string or a JSON number", async () => {
		for (const price of ["19.99", 19.99, "0.3", 0.3, "10", 10, "-4.5", "1e2"]) {
			expect(await errorsOf({ price }, { price: ["numeric", "multiple_of:0.01"] })).toEqual(
				{},
			);
		}
	});

	test("a value off the step, a non-number and a zero step fail", async () => {
		for (const price of ["19.995", 0.001, "abc"]) {
			expect(await errorsOf({ price }, { price: ["multiple_of:0.01"] })).toEqual({
				price: ["The price field must be a multiple of 0.01."],
			});
		}
		expect(await errorsOf({ price: "5" }, { price: ["multiple_of:0"] })).toEqual({
			price: ["The price field must be a multiple of 0."],
		});
	});
});

describe("decimal:min[,max] counts the digits after the point as written", () => {
	test("values within the places pass", async () => {
		const pass: Record<string, unknown[]> = {
			"decimal:2": ["19.99", "-0.10", 19.99],
			"decimal:0,2": ["19", "19.9", "19.99", "+.5", 20],
			"decimal:1,3": ["1.5", "1.555"],
		};
		for (const [rule, values] of Object.entries(pass)) {
			for (const price of values) {
				expect(await errorsOf({ price }, { price: [rule] })).toEqual({});
			}
		}
	});

	test("other places and non-decimals fail with Laravel's message", async () => {
		expect(await errorsOf({ price: "19.9" }, { price: ["decimal:2"] })).toEqual({
			price: ["The price field must have 2 decimal places."],
		});
		for (const price of ["19.999", "abc", "1e3"]) {
			expect(await errorsOf({ price }, { price: ["decimal:0,2"] })).toEqual({
				price: ["The price field must have 0-2 decimal places."],
			});
		}
	});
});
