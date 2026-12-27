/**
 * Regression: a reorder on page 2 posted positions 0..n-1, the same as page
 * 1's, so the two pages' rows interleaved. The client now sends the page's
 * first row position and the server writes offset + index.
 */
import { describe, expect, test } from "bun:test";
import { pageOffset } from "../tableBlock";

describe("pageOffset", () => {
	test("is 0 for an unpaginated table", () => {
		expect(pageOffset(undefined, { page: 3, perPage: 10 })).toBe(0);
	});

	test("is 0 on the first page", () => {
		expect(pageOffset({ perPage: 25 }, {})).toBe(0);
	});

	test("counts the rows of the pages before", () => {
		expect(pageOffset({ perPage: 25 }, { page: 3 })).toBe(50);
	});

	test("prefers the chosen page size", () => {
		expect(pageOffset({ perPage: 25 }, { page: 2, perPage: 10 })).toBe(10);
	});
});
