/**
 * Stat and chart poll() take a number of seconds or a function, like
 * Stat::poll / ChartBuilder::poll in PHP: a whole number, at least 5, a
 * function's result checked when the node is built.
 */
import { describe, expect, test } from "bun:test";
import { S } from "../src";

const s = new S();

function wirePoll(node: { toJSON(): unknown }): unknown {
	return (node.toJSON() as { options: { poll?: unknown } }).options.poll;
}

describe("poll() parity with PHP", () => {
	test("a stat takes a function and resolves it when built", () => {
		expect(
			wirePoll(
				s
					.stat("Signups")
					.value(1)
					.poll(() => 30),
			),
		).toBe(30);
	});

	test("a chart takes a function and resolves it when built", () => {
		const chart = s
			.chart("visits", "line")
			.query(() => [])
			.poll(() => 15);
		expect(wirePoll(chart)).toBe(15);
	});

	test("a function's result under the floor throws when built", () => {
		const stat = s
			.stat("Signups")
			.value(1)
			.poll(() => 2);
		expect(() => stat.toJSON()).toThrow("at least 5 seconds");
	});

	test("fractional seconds are refused, as in PHP's int", () => {
		expect(() => s.stat("Signups").value(1).poll(7.5)).toThrow("at least 5 seconds");
		expect(() => s.chart("visits", "line").poll(7.5)).toThrow("at least 5 seconds");
	});
});
