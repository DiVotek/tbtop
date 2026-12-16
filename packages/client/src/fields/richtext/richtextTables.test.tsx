import { describe, expect, it } from "bun:test";
import "./lexicalCore";
import { INSERT_HORIZONTAL_RULE_COMMAND } from "@lexical/react/LexicalHorizontalRuleNode";
import { INSERT_TABLE_COMMAND } from "@lexical/table";
import { act, render, waitFor } from "@testing-library/react";
import {
	$getRoot,
	FORMAT_ELEMENT_COMMAND,
	type LexicalCommand,
	type LexicalEditor,
	type SerializedEditorState,
} from "lexical";
import { RichtextForm, type RichtextValue } from "./richtextField";
import { RichtextView } from "./richtextView";

const PARAGRAPH = {
	children: [
		{
			type: "text",
			text: "Hello",
			format: 0,
			detail: 0,
			mode: "normal",
			style: "",
			version: 1,
		},
	],
	direction: null,
	format: "",
	indent: 0,
	type: "paragraph",
	version: 1,
	textFormat: 0,
	textStyle: "",
};

function documentOf(children: unknown[]): SerializedEditorState {
	const doc = {
		root: { children, direction: null, format: "", indent: 0, type: "root", version: 1 },
	};
	return doc as unknown as SerializedEditorState;
}

async function mountedEditor(container: HTMLElement): Promise<LexicalEditor> {
	let editor: LexicalEditor | undefined;
	await waitFor(() => {
		const root = container.querySelector<HTMLElement>("[contenteditable]");
		editor = (root as (HTMLElement & { __lexicalEditor?: LexicalEditor }) | null)
			?.__lexicalEditor;
		expect(editor).toBeDefined();
	});
	if (!editor) {
		throw new Error("editor did not mount");
	}
	return editor;
}

async function mount() {
	const emitted: Array<RichtextValue | null> = [];
	const { container, getByLabelText } = render(
		<RichtextForm
			name="body"
			value={documentOf([PARAGRAPH])}
			onChange={(next) => emitted.push(next)}
		/>,
	);
	const editor = await mountedEditor(container);
	return { container, getByLabelText, editor, saved: () => JSON.stringify(emitted.at(-1)) };
}

// Outside a browser event Lexical reads the caret back from the DOM, which the
// test environment does not keep; placing it in the same update as the command
// gives the command the caret a click on the toolbar would.
function atCaret<T>(editor: LexicalEditor, command: LexicalCommand<T>, payload: T) {
	act(() => {
		editor.update(() => {
			$getRoot().getFirstDescendant()?.selectEnd();
			editor.dispatchCommand(command, payload);
		});
	});
}

describe("richtext tables, dividers and alignment", () => {
	it("offers alignment, table and divider in the toolbar", async () => {
		const { getByLabelText } = await mount();
		for (const label of ["Alignment", "Table", "Divider"]) {
			expect(getByLabelText(label)).toBeDefined();
		}
	});

	it("saves alignment as the block's format and marks the alignment button active", async () => {
		const { editor, getByLabelText, saved } = await mount();

		atCaret(editor, FORMAT_ELEMENT_COMMAND, "center");

		await waitFor(() => expect(saved()).toContain('"format":"center"'));
		await waitFor(() =>
			expect(getByLabelText("Alignment").hasAttribute("data-active")).toBe(true),
		);
	});

	it("inserts a divider", async () => {
		const { container, editor, saved } = await mount();

		atCaret(editor, INSERT_HORIZONTAL_RULE_COMMAND, undefined);

		await waitFor(() => expect(container.querySelector("hr")).not.toBeNull());
		expect(saved()).toContain('"type":"horizontalrule"');
	});

	it("inserts a table with a header row, and the view renders the saved document", async () => {
		const { container, editor } = await mount();

		atCaret(editor, INSERT_TABLE_COMMAND, {
			rows: "3",
			columns: "3",
			includeHeaders: { rows: true, columns: false },
		});

		await waitFor(() => expect(container.querySelectorAll("th")).toHaveLength(3));
		expect(container.querySelectorAll("td")).toHaveLength(6);

		const view = render(<RichtextView state={editor.getEditorState().toJSON()} />);
		await waitFor(() => expect(view.container.querySelectorAll("th, td")).toHaveLength(9));
	});
});
