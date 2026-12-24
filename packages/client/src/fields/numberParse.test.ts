import { describe, expect, test } from "bun:test";
import { canonicalNumber, parseNumber } from "./numberParse";

describe("parseNumber", () => {
	test.each([
		["12,5", 12.5],
		["12.5", 12.5],
		["1 299,00", 1299],
		["1\u00a0299,00", 1299],
		["1\u202f299.5", 1299.5],
		["1'299.50", 1299.5],
		["1,299.50", 1299.5],
		["1.299,50", 1299.5],
		["1,299,000", 1299000],
		["1.299.000", 1299000],
		// a single separator is always the decimal one
		["1,299", 1.299],
		["1.299", 1.299],
		[",5", 0.5],
		["-3,25", -3.25],
		["+7", 7],
		["12,", 12],
		["0", 0],
		[" 42 ", 42],
		["1234,5", 1234.5],
	])("%p reads as %p", (text, expected) => {
		expect(parseNumber(text)).toBe(expected);
	});

	test.each([
		[""],
		["-"],
		[","],
		["abc"],
		["1,2,3.4.5"],
		["1e3"],
		["5-"],
		["1234.599.9"],
		["1 2"],
		["12,34,5"],
	])("%p holds no number", (text) => {
		expect(parseNumber(text)).toBeNull();
	});
});

describe("canonicalNumber", () => {
	test("keeps the digits typed after the decimal separator", () => {
		expect(canonicalNumber("1 299,00")).toBe("1299.00");
		expect(canonicalNumber(",50")).toBe("0.50");
	});
});
