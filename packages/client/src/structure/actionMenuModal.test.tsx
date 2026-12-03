/**
 * A modal action inside a dropdown menu (row action group, S::dropdown) must
 * survive interaction: the dialog may not live inside the Radix menu item, or a
 * click in the dialog closes the menu and unmounts the dialog with it.
 */
import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { clearBlockRegistry } from "../render/blockRegistry";
import { ensureBuiltinsRegistered } from "../render/registerBuiltins";
import { renderNode } from "../render/structureRenderer";
import { RowProvider } from "./rowContext";
import { s } from "./structure";
import { type RowActionEntry, RowActionsCell } from "./table/rowActions";
import { wrapForStructure } from "./testFixtures";
import type { ActionConfig } from "./types";

beforeEach(() => {
	clearBlockRegistry();
	ensureBuiltinsRegistered();
});

afterEach(() => {
	clearBlockRegistry();
});

const Wrap = wrapForStructure(() => new Response("{}"));

function modalAction(onSave: () => void): ActionConfig {
	return {
		name: "edit",
		label: "Edit",
		modal: {
			title: "Edit record",
			body: (sb: typeof s) =>
				sb.stack([
					sb.action({ name: "save", label: "Save", handler: async () => onSave() }),
				]),
		},
	} as ActionConfig;
}

async function press(el: Element) {
	await act(async () => {
		fireEvent.pointerDown(el, { bubbles: true, cancelable: true, isPrimary: true, button: 0 });
		fireEvent.pointerUp(el, { bubbles: true, cancelable: true, isPrimary: true, button: 0 });
		fireEvent.click(el, { bubbles: true, cancelable: true });
	});
}

async function openMenuAndSave(ui: ReactNode, saves: { count: number }) {
	const view = render(<Wrap>{ui}</Wrap>);
	await press(await view.findByTestId("action-group-trigger"));
	await press(await view.findByTestId("action-edit"));
	expect(await view.findByText("Edit record")).toBeTruthy();
	await press(await view.findByTestId("action-save"));
	await waitFor(() => expect(saves.count).toBe(1));
	expect(view.queryByText("Edit record")).not.toBeNull();
	return view;
}

describe("modal action inside a dropdown menu", () => {
	test("row action group: Save inside the modal runs its handler", async () => {
		const saves = { count: 0 };
		const group: RowActionEntry = {
			kind: "actionGroup",
			label: "Actions",
			children: [{ kind: "action", options: modalAction(() => saves.count++), meta: {} }],
		};
		await openMenuAndSave(
			<RowProvider value={{ id: "1" }}>
				<RowActionsCell actions={[group]} />
			</RowProvider>,
			saves,
		);
	});

	test("S::dropdown (actionGroup as=dropdown): Save inside the modal runs its handler", async () => {
		const saves = { count: 0 };
		const node = s.actionGroup(
			"More",
			[s.action(modalAction(() => saves.count++))],
			"dropdown",
		);
		await openMenuAndSave(renderNode(node), saves);
	});
});
