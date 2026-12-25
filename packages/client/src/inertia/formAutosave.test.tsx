// A form with the server's `autosave` option posts its named action after a
// pause, quietly: no reset of what is typed, only unrendered values (a lock
// version) written back, "Saved at" in the indicator, and a manual action
// that runs after it sends the new lock version.
import { describe, expect, test } from "bun:test";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderNode } from "../render/structureRenderer";
import { wrapForStructure as wrap } from "../structure/testFixtures";
import type { StructureNode } from "../structure/types";
import { materialize } from "./materialize";

type Bag = Record<string, unknown>;

function node(kind: string, options: Bag, name?: string): StructureNode {
	return { kind, options, meta: {}, ...(name ? { name } : {}) } as StructureNode;
}

function buildForm(autosave: Bag | undefined): StructureNode {
	const raw = node(
		"form",
		{
			name: "page",
			children: [
				node("text", { label: "Title" }, "title"),
				node("unsavedIndicator", {}),
				node(
					"action",
					{
						label: "Publish",
						spec: { type: "server", needs: ["form"], validate: false },
					},
					"publish",
				),
			],
			...(autosave ? { autosave } : {}),
		},
		"page",
	);
	return materialize(raw, {
		basePath: "/admin/pages/1",
		data: { page: { title: "Draft", lock_version: 1 } },
	});
}

interface Call {
	path: string;
	form: Bag;
}

function server(calls: Call[]) {
	return async (req: Request) => {
		const body = (await req.json()) as { payload: { form: Bag } };
		const path = new URL(req.url, "http://x").pathname;
		calls.push({ path, form: body.payload.form });
		const effects = path.endsWith("/saveDraft")
			? [{ kind: "setFormData", data: { lock_version: 2, title: "from server" } }]
			: [];
		return new Response(JSON.stringify({ effects }), {
			headers: { "Content-Type": "application/json" },
		});
	};
}

describe("form autosave", () => {
	test("posts the action after a pause and keeps what is typed", async () => {
		const calls: Call[] = [];
		const Wrap = wrap(server(calls));
		const view = render(
			<Wrap>{renderNode(buildForm({ action: "saveDraft", idle: 0.05, max: 5 }))}</Wrap>,
		);
		const input = (await waitFor(() => view.getByLabelText("Title"))) as HTMLInputElement;
		await userEvent.setup().type(input, "!");
		expect(view.getByTestId("unsaved-indicator")).toBeTruthy();

		await waitFor(() => expect(view.queryByTestId("autosaved-indicator")).toBeTruthy());
		expect(calls).toEqual([
			{
				path: "/admin/pages/1/actions/saveDraft",
				form: { title: "Draft!", lock_version: 1 },
			},
		]);
		// The answer may not overwrite a rendered field.
		expect(input.value).toBe("Draft!");
		expect(view.getByTestId("autosaved-indicator").textContent).toContain("Saved at");

		await act(async () => {
			fireEvent.click(view.getByText("Publish"));
		});
		await waitFor(() => expect(calls).toHaveLength(2));
		expect(calls[1]).toEqual({
			path: "/admin/pages/1/actions/publish",
			form: { title: "Draft!", lock_version: 2 },
		});
	});

	test("a form without autosave posts nothing on its own", async () => {
		const calls: Call[] = [];
		const Wrap = wrap(server(calls));
		const view = render(<Wrap>{renderNode(buildForm(undefined))}</Wrap>);
		const input = (await waitFor(() => view.getByLabelText("Title"))) as HTMLInputElement;
		await userEvent.setup().type(input, "!");
		await new Promise((r) => setTimeout(r, 150));
		expect(calls).toHaveLength(0);
		expect(view.getByTestId("unsaved-indicator")).toBeTruthy();
	});
});
