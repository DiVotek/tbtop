// submit('name') from outside that form (a page header Save, or a button in
// another form) must post the target form's values, gate on its schema and
// land its errors on its fields. router is mocked in its own file:
// mock.module is process-global.
import { afterEach, describe, expect, mock, test } from "bun:test";
import * as inertiaReact from "@inertiajs/react";
import { render, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderNode } from "../render/structureRenderer";
import { wrapForStructure as wrap } from "../structure/testFixtures";
import type { StructureNode } from "../structure/types";
import { materialize } from "./materialize";

interface Posted {
	path: string;
	data: unknown;
}
let posted: Posted[] = [];
let serverErrors: Record<string, string> | undefined;

mock.module("@inertiajs/react", () => ({
	...inertiaReact,
	router: {
		post: mock((path: string, data: unknown, opts?: Record<string, (x: unknown) => void>) => {
			posted.push({ path, data });
			if (serverErrors) {
				opts?.onError?.(serverErrors);
			} else {
				opts?.onSuccess?.({ flash: {} });
			}
			opts?.onFinish?.(undefined);
		}),
		on: mock(() => () => {}),
		visit: mock(() => {}),
	},
}));

function node(kind: string, options: Record<string, unknown>, name?: string): StructureNode {
	return { kind, options, meta: {}, ...(name ? { name } : {}) } as StructureNode;
}

function page(record: Record<string, unknown>, rules: Record<string, unknown> = {}): StructureNode {
	const raw = node("stack", {
		children: [
			node(
				"action",
				{ label: "Header save", spec: { type: "submit", form: "post" } },
				"headerSave",
			),
			node(
				"form",
				{
					children: [
						node("text", { label: "Title", ...rules }, "title"),
						node("text", { label: "Slug" }, "slug"),
					],
				},
				"post",
			),
			node(
				"form",
				{
					children: [
						node("text", { label: "Note" }, "note"),
						node(
							"action",
							{
								label: "Save post from here",
								spec: { type: "submit", form: "post" },
							},
							"crossSave",
						),
					],
				},
				"other",
			),
		],
	});
	return materialize(raw, {
		basePath: "/admin/qa",
		data: { post: record, other: { note: "from other" } },
	});
}

afterEach(() => {
	posted = [];
	serverErrors = undefined;
});

describe("submit targeting another form", () => {
	test("a header action posts the target form's current values", async () => {
		const Wrap = wrap(() => new Response("{}"));
		const view = render(<Wrap>{renderNode(page({ title: "Hello", slug: "hello" }))}</Wrap>);
		const user = userEvent.setup();
		const slug = (await view.findByLabelText("Slug")) as HTMLInputElement;
		await user.clear(slug);
		await user.type(slug, "edited");
		await user.click(view.getByTestId("action-headerSave"));
		await waitFor(() => expect(posted).toHaveLength(1));
		expect(posted[0]).toEqual({
			path: "/admin/qa/forms/post",
			data: { title: "Hello", slug: "edited" },
		});
	});

	test("a button in another form posts the target form, not its own", async () => {
		const Wrap = wrap(() => new Response("{}"));
		const view = render(<Wrap>{renderNode(page({ title: "Hello", slug: "hello" }))}</Wrap>);
		await view.findByLabelText("Note");
		await userEvent.setup().click(view.getByTestId("action-crossSave"));
		await waitFor(() => expect(posted).toHaveLength(1));
		expect(posted[0]).toEqual({
			path: "/admin/qa/forms/post",
			data: { title: "Hello", slug: "hello" },
		});
	});

	test("server errors land on the target form's fields", async () => {
		serverErrors = { title: "Title is taken" };
		const Wrap = wrap(() => new Response("{}"));
		const view = render(<Wrap>{renderNode(page({ title: "Hello", slug: "hello" }))}</Wrap>);
		await view.findByLabelText("Title");
		await userEvent.setup().click(view.getByTestId("action-headerSave"));
		expect(await view.findByText("Title is taken")).toBeTruthy();
	});

	test("the target form's schema gates the header action", async () => {
		const Wrap = wrap(() => new Response("{}"));
		const view = render(
			<Wrap>
				{renderNode(page({ title: "", slug: "" }, { constraints: { required: true } }))}
			</Wrap>,
		);
		await view.findByLabelText(/Title/);
		await userEvent.setup().click(view.getByTestId("action-headerSave"));
		await new Promise((r) => setTimeout(r, 50));
		expect(posted).toHaveLength(0);
	});
});
