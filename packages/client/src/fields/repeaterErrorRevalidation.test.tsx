/**
 * Repeater errors follow the user's edits:
 * - a row's sub-field error clears (or is replaced by the current client
 *   error) when that sub-field is edited and blurred, like a top-level field;
 * - a row's error never shows a second time under the whole repeater — the
 *   repeater's chrome carries only its own error (min/max/required);
 * - the repeater's own error is re-checked when rows are added or removed.
 */
import { describe, expect, test } from "bun:test";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { compileConstraints, type FieldConstraints } from "../inertia/constraints";
import { ensureBuiltinsRegistered } from "../render/registerBuiltins";
import { renderNode } from "../render/structureRenderer";
import { s } from "../structure/structure";
import { wrapForStructure as wrap } from "../structure/testFixtures";

ensureBuiltinsRegistered();

type Row = Record<string, unknown>;

function throwFieldErrors(fields: Record<string, string>): () => Promise<void> {
	return async () => {
		const err = new Error("validation") as Error & { fields: Record<string, string> };
		err.fields = fields;
		throw err;
	};
}

async function mountRepeater(input: {
	rows: Row[];
	serverErrors: Record<string, string>;
	constraints?: Record<string, FieldConstraints>;
}) {
	const schema = input.constraints ? compileConstraints(input.constraints) : undefined;
	const node = s.form({ query: async () => ({ items: input.rows }), schema }, [
		s.repeater({
			name: "items",
			label: "Items",
			fields: (sb) => [sb.text({ name: "label", label: "Label" })],
		}),
		s.action({ name: "save", handler: throwFieldErrors(input.serverErrors) }),
	]);
	const Wrap = wrap(() => new Response("{}"));
	const view = render(<Wrap>{renderNode(node)}</Wrap>);
	await waitFor(() =>
		expect(view.container.querySelectorAll("[data-repeater-item]").length).toBe(
			input.rows.length,
		),
	);
	const save = await view.findByTestId("action-save");
	await act(async () => {
		fireEvent.click(save);
	});
	await waitFor(() =>
		expect(view.container.querySelector("[data-testid^='field-error-']")).not.toBeNull(),
	);
	return view;
}

function errorText(container: HTMLElement, name: string): string | null {
	const el = container.querySelector(`[data-testid="field-error-${name}"]`);
	return el ? (el.textContent ?? "") : null;
}

function labelInput(container: HTMLElement, index: number): HTMLInputElement {
	const el = container.querySelector(`[data-field-name="items.${index}.label"] input`);
	if (!(el instanceof HTMLInputElement)) {
		throw new Error(`label input of row ${index} missing`);
	}
	return el;
}

async function editAndBlur(input: HTMLInputElement, value: string): Promise<void> {
	const user = userEvent.setup();
	await user.clear(input);
	if (value !== "") {
		await user.type(input, value);
	}
	await user.tab();
}

describe("repeater row errors", () => {
	test("a row's error is not repeated under the repeater itself", async () => {
		const { container } = await mountRepeater({
			rows: [{ label: "" }],
			serverErrors: { "items.0.label": "The label field is required." },
		});
		expect(errorText(container, "items.0.label")).toBe("The label field is required.");
		expect(errorText(container, "items")).toBeNull();
	});

	test("the repeater's own error still shows next to a row error", async () => {
		const { container } = await mountRepeater({
			rows: [{ label: "" }],
			serverErrors: {
				items: "The items field must have at least 2 items.",
				"items.0.label": "The label field is required.",
			},
		});
		expect(errorText(container, "items")).toBe("The items field must have at least 2 items.");
		expect(errorText(container, "items.0.label")).toBe("The label field is required.");
	});

	test("editing a sub-field back to valid clears its server error on blur", async () => {
		const { container } = await mountRepeater({
			rows: [{ label: "" }],
			serverErrors: { "items.0.label": "The label field is required." },
			constraints: { "items.*.label": { max: 50 } },
		});
		await editAndBlur(labelInput(container, 0), "Fixed");
		expect(errorText(container, "items.0.label")).toBeNull();
		expect(labelInput(container, 0).getAttribute("aria-invalid")).toBeNull();
	});

	test("a sub-field still invalid on the client shows the client error on blur", async () => {
		const { container } = await mountRepeater({
			rows: [{ label: "ok" }],
			serverErrors: { "items.0.label": "The label has already been taken." },
			constraints: { "items.*.label": { required: true } },
		});
		await editAndBlur(labelInput(container, 0), "");
		expect(errorText(container, "items.0.label")).toBe("Required");
		expect(errorText(container, "items")).toBeNull();
	});

	test("fixing one row keeps a sibling row's server error", async () => {
		const { container } = await mountRepeater({
			rows: [{ label: "a" }, { label: "b" }],
			serverErrors: {
				"items.0.label": "The label has already been taken.",
				"items.1.label": "The label has already been taken.",
			},
			constraints: { "items.*.label": { required: true } },
		});
		await editAndBlur(labelInput(container, 0), "unique");
		expect(errorText(container, "items.0.label")).toBeNull();
		expect(errorText(container, "items.1.label")).toBe("The label has already been taken.");
		expect(errorText(container, "items")).toBeNull();
	});

	test("the repeater's own error clears when a row is added", async () => {
		const { container, getByText } = await mountRepeater({
			rows: [{ label: "a" }],
			serverErrors: { items: "The items field must have at least 2 items." },
			constraints: { "items.*.label": { required: true } },
		});
		expect(errorText(container, "items")).toBe("The items field must have at least 2 items.");
		await act(async () => {
			fireEvent.click(getByText("Add item"));
		});
		await waitFor(() => expect(errorText(container, "items")).toBeNull());
	});

	test("the repeater's own error comes back from the client when a row is removed", async () => {
		const { container, getAllByLabelText } = await mountRepeater({
			rows: [{ label: "a" }, { label: "b" }],
			serverErrors: { "items.1.label": "The label has already been taken." },
			constraints: { items: { min: 2 } },
		});
		const remove = getAllByLabelText("Remove item")[0];
		await act(async () => {
			fireEvent.click(remove as HTMLElement);
		});
		await waitFor(() => expect(errorText(container, "items")).toBe("Must be at least 2"));
	});
});
