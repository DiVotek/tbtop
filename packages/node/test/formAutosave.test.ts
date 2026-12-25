import { describe, expect, test } from "bun:test";
import { S } from "../src";

const s = new S();

function autosaveOf(form: ReturnType<typeof s.form>): unknown {
	return (JSON.parse(JSON.stringify(form)) as { options: { autosave?: unknown } }).options
		.autosave;
}

describe("form autosave", () => {
	test("serializes with its default timing", () => {
		expect(autosaveOf(s.form("page", []).autosave("saveDraft"))).toEqual({
			action: "saveDraft",
			idle: 10,
			max: 60,
		});
	});

	test("serializes custom timing", () => {
		expect(autosaveOf(s.form("page", []).autosave("saveDraft", { idle: 5, max: 30 }))).toEqual({
			action: "saveDraft",
			idle: 5,
			max: 30,
		});
	});

	test("is off by default and for a null action", () => {
		expect(autosaveOf(s.form("page", []))).toBeUndefined();
		expect(autosaveOf(s.form("page", []).autosave("saveDraft").autosave(null))).toBeUndefined();
	});

	test("rejects timing that cannot work", () => {
		expect(() => s.form("page", []).autosave("saveDraft", { idle: 0 })).toThrow();
		expect(() => s.form("page", []).autosave("saveDraft", { idle: 30, max: 10 })).toThrow();
	});
});
