import { describe, expect, test } from "bun:test";
import { S } from "../src";

const wire = (value: unknown): unknown => JSON.parse(JSON.stringify(value));

describe("displayAlert node meta (#492)", () => {
	test("hiddenIf ships on the alert's meta and survives later modifiers", () => {
		const s = new S();
		const base = s.displayAlert("Goes live at the scheduled time");
		const node = base.hiddenIf("status", "!=", "scheduled").color("warning").toNode();
		expect(wire(node.meta.hiddenIf)).toEqual({
			op: "neq",
			field: "status",
			value: "scheduled",
		});
		expect(node.options.color).toBe("warning");
		expect(s.displayAlert("Always").toNode().meta).toEqual({});
	});

	test("a copy does not share the meta of the block it came from", () => {
		const s = new S();
		const base = s.displayAlert("x").hiddenIf("a", "=", 1);
		const copy = base.title("Note").disabledIf("b", "=", 2);
		expect(base.toNode().meta.disabledIf).toBeUndefined();
		expect(wire(copy.toNode().meta.hiddenIf)).toEqual({ op: "eq", field: "a", value: 1 });
	});
});
