// haltModal from a form-submit handler arrives as Inertia flash; the submit
// applies it to the modal the form sits in (flash delivery has no modal body).
import { describe, expect, mock, spyOn, test } from "bun:test";
import { settleSubmittedForm } from "./effects";

const flash = (effects: unknown[]) => ({ "tbtop.effects": effects });

describe("settleSubmittedForm: haltModal", () => {
	test("halts the enclosing modal and leaves the form unsaved", () => {
		const halt = mock((_message: string, _level?: string) => {});
		const commit = mock((_data: Record<string, unknown>) => {});
		const finish = mock(() => {});
		const form = { data: { name: "taken" }, reset: mock(() => {}) };
		settleSubmittedForm(
			form as never,
			flash([{ kind: "haltModal", message: "Name already taken", level: "warning" }]),
			{
				secretFields: [],
				commit,
				finish,
				modal: { close: () => {}, closeAll: () => {}, halt },
			},
		);
		expect(halt).toHaveBeenCalledWith("Name already taken", "warning");
		expect(commit).not.toHaveBeenCalled();
		expect(form.reset).not.toHaveBeenCalled();
		expect(finish).toHaveBeenCalledTimes(1);
	});

	test("warns when the form is not in a modal", () => {
		const warn = spyOn(console, "warn").mockImplementation(() => {});
		settleSubmittedForm(
			{ data: {}, reset: () => {} } as never,
			flash([{ kind: "haltModal", message: "x" }]),
			{
				secretFields: [],
			},
		);
		expect(warn.mock.calls[0]?.[0]).toContain("haltModal");
		warn.mockRestore();
	});

	test("without haltModal the submitted values are committed", () => {
		const commit = mock((_data: Record<string, unknown>) => {});
		settleSubmittedForm({ data: { a: 1 }, reset: () => {} } as never, flash([]), {
			secretFields: [],
			commit,
		});
		expect(commit).toHaveBeenCalledWith({ a: 1 });
	});
});
