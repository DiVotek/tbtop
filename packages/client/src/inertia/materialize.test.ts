import { describe, expect, it, mock } from "bun:test";
import * as inertiaReact from "@inertiajs/react";
import type { AdminClient } from "../data/client";
import { registerFields } from "../render/registerFields";
import type { ClientActionContext, StructureNode } from "../structure/types";
import { defineCustomAction } from "./customActions";
import { materialize } from "./materialize";

// materializeActions' submitHandler calls router.post directly. bun's
// mock.module is process-global, so spread the real module and override only
// router (mirroring inertia/AdminPageContent.test.tsx) to avoid leaking a
// prop-dropping stub for Link/usePage/etc. into other test files.
let postImpl: (
	url: string,
	data: unknown,
	options: {
		onSuccess?: (page: { flash: Record<string, unknown> }) => void;
		onError?: (errors: Record<string, string>) => void;
	},
) => void = () => {};

mock.module("@inertiajs/react", () => ({
	...inertiaReact,
	router: {
		post: (url: string, data: unknown, options: Record<string, unknown>) =>
			postImpl(url, data, options as never),
		on: mock(() => () => {}),
	},
}));

function node(kind: string, options: Record<string, unknown>, name?: string): StructureNode {
	return { kind, options, meta: {}, ...(name ? { name } : {}) } as StructureNode;
}

function opts(n: StructureNode): Record<string, unknown> {
	return n.options as Record<string, unknown>;
}

function fakeCtx(overrides: Partial<ClientActionContext> = {}): ClientActionContext {
	return {
		client: {} as AdminClient,
		user: null,
		params: {},
		navigate: () => {},
		notify: () => {},
		t: (k) => k,
		...overrides,
	};
}

const BASE = { basePath: "/admin/posts", data: {} };

// collectConstraints tells fields from layout through the block registry,
// so the form schema is only meaningful once the built-in kinds are known.
registerFields();

function schemaOf(form: StructureNode, defaultContentLocale = "en") {
	const out = materialize(form, { ...BASE, defaultContentLocale });
	return opts(out).schema as { parse: (i: unknown) => unknown };
}

function issuesOf(
	schema: { parse: (i: unknown) => unknown },
	input: unknown,
): { path: (string | number)[]; message: string }[] {
	try {
		schema.parse(input);
		return [];
	} catch (error) {
		return (error as { issues: { path: (string | number)[]; message: string }[] }).issues;
	}
}

describe("materialize actions", () => {
	it("materializes actions nested in field affixes with the enclosing form", () => {
		const action = node("action", { spec: { type: "server", needs: ["form"] } }, "inspect");
		const form = node(
			"form",
			{ children: [node("text", { suffix: action }, "title")] },
			"post",
		);
		const out = materialize(form, BASE);
		const field = (opts(out).children as StructureNode[])[0];
		expect(field).toBeDefined();
		if (!field) {
			return;
		}
		const suffix = opts(field).suffix as StructureNode;

		expect(typeof opts(suffix).handler).toBe("function");
		expect(opts(suffix).consumesForm).toBe(true);
	});

	it("maps a visit spec to a url option", () => {
		const out = materialize(
			node("action", { label: "Back", spec: { type: "visit", href: "/admin" } }, "back"),
			BASE,
		);
		expect(opts(out).url).toBe("/admin");
		expect(opts(out).spec).toBeUndefined();
	});

	it("carries newTab from a visit spec to the url option", () => {
		const out = materialize(
			node(
				"action",
				{ label: "Site", spec: { type: "visit", href: "https://x.test", newTab: true } },
				"site",
			),
			BASE,
		);
		expect(opts(out).url).toBe("https://x.test");
		expect(opts(out).newTab).toBe(true);
	});

	it("marks a server action without needs:['form'] as consumesForm:false (Cancel must skip pre-flight)", () => {
		const out = materialize(
			node("action", { spec: { type: "server", needs: [] } }, "cancel"),
			BASE,
		);
		expect(opts(out).consumesForm).toBe(false);
	});

	it("marks form-consuming actions as consumesForm:true (server needs:['form'] and submit)", () => {
		const server = materialize(
			node("action", { spec: { type: "server", needs: ["form"] } }, "save"),
			BASE,
		);
		expect(opts(server).consumesForm).toBe(true);

		const submit = materialize(node("action", { spec: { type: "submit" } }, "save"), BASE);
		expect(opts(submit).consumesForm).toBe(true);
	});

	it("marks a needs:['form'] action with validate:false as consumesForm:false (opted out of the gate)", () => {
		const out = materialize(
			node(
				"action",
				{ spec: { type: "server", needs: ["form"], validate: false } },
				"addBlock",
			),
			BASE,
		);
		expect(opts(out).consumesForm).toBe(false);
	});

	it("maps a server spec to a handler posting needs-driven payload and running effects", async () => {
		const calls: { path: string; body: unknown }[] = [];
		const notifications: string[] = [];
		const client = {
			post: async (path: string, body: unknown) => {
				calls.push({ path, body });
				return { effects: [{ kind: "notify", message: "done" }] };
			},
		} as unknown as AdminClient;

		const out = materialize(
			node("action", { spec: { type: "server", needs: ["row", "selection"] } }, "publish"),
			BASE,
		);
		const handler = opts(out).handler as (ctx: ClientActionContext) => Promise<void>;
		await handler(
			fakeCtx({
				client,
				row: { id: 7 },
				table: {
					rows: [],
					selectedIds: ["1", "2"],
					queryParams: {},
					refresh: () => {},
					setQuery: () => {},
				},
				notify: (msg) => notifications.push(msg.message),
			}),
		);

		expect(calls[0]?.path).toBe("/admin/posts/actions/publish");
		expect(calls[0]?.body).toEqual({
			payload: { row: { id: 7 }, selection: ["1", "2"], params: {} },
		});
		expect(notifications).toEqual(["done"]);
	});

	it("sends the table a selection came from, and its state when every matching row is picked", async () => {
		const bodies: unknown[] = [];
		const client = {
			post: async (_path: string, body: unknown) => {
				bodies.push(body);
				return { effects: [] };
			},
		} as unknown as AdminClient;
		const out = materialize(
			node("action", { spec: { type: "server", needs: ["selection"] } }, "archive"),
			BASE,
		);
		const handler = opts(out).handler as (ctx: ClientActionContext) => Promise<void>;
		const table = (allMatching: boolean) => ({
			name: "posts",
			rows: [],
			selectedIds: ["1", "2"],
			allMatching,
			queryParams: {
				page: 3,
				perPage: 25,
				search: "alpha",
				tab: "live",
				sort: "title:desc",
				filters: { status: "draft" },
			},
			refresh: () => {},
			setQuery: () => {},
		});

		await handler(fakeCtx({ client, table: table(false) }));
		await handler(fakeCtx({ client, table: table(true) }));

		expect(bodies).toEqual([
			{
				payload: {
					selection: ["1", "2"],
					bulk: { table: "posts", all: false },
					params: {},
				},
			},
			{
				payload: {
					selection: ["1", "2"],
					bulk: {
						table: "posts",
						all: true,
						query: "sort=title&dir=desc&search=alpha&tab=live&filters%5Bstatus%5D=draft",
					},
					params: {},
				},
			},
		]);
	});

	it("runs a registered custom action with its params", async () => {
		const calls: unknown[] = [];
		defineCustomAction("materialize-test-custom", async (_ctx, params) => {
			calls.push(params);
		});
		const out = materialize(
			node(
				"action",
				{ spec: { type: "custom", handler: "materialize-test-custom", params: { id: 7 } } },
				"custom",
			),
			BASE,
		);
		const handler = opts(out).handler as (ctx: ClientActionContext) => Promise<void>;

		await handler(fakeCtx());

		expect(calls).toEqual([{ id: 7 }]);
	});

	it("rejects an unregistered custom action with its handler name", async () => {
		const out = materialize(
			node("action", { spec: { type: "custom", handler: "missing-materialize-handler" } }),
			BASE,
		);
		const handler = opts(out).handler as (ctx: ClientActionContext) => Promise<void>;

		await expect(handler(fakeCtx())).rejects.toThrow("missing-materialize-handler");
	});

	it("keeps a confirmed custom action modal open when its handler is unregistered", async () => {
		const calls: string[] = [];
		const out = materialize(
			node("action", {
				confirm: { title: "Really?" },
				spec: { type: "custom", handler: "missing-confirmed-handler" },
			}),
			BASE,
		);
		const modal = opts(out).modal as {
			body: { options: { children: { options: { handler: unknown } }[] } };
		};
		const handler = modal.body.options.children[0]?.options.handler as (
			ctx: ClientActionContext,
		) => Promise<void>;

		await expect(
			handler(fakeCtx({ modal: { close: () => calls.push("close"), closeAll: () => {} } })),
		).rejects.toThrow("missing-confirmed-handler");
		expect(calls).toEqual([]);
	});

	it("marks the form clean before applying effects, so a redirect after save does not hit the unsaved guard", async () => {
		// Regression: a create-modal save that returns closeModal+redirect left
		// the form controller dirty. A redirect effect is a plain GET router.visit,
		// so the unsaved-changes guard saw isDirty=true and threw up a native
		// "leave site?"/confirm prompt right after a successful save. The guard
		// reads form.isDirty at visit time, so form.reset() must run first.
		const client = {
			post: async () => ({
				effects: [{ kind: "closeModal" }],
			}),
		} as unknown as AdminClient;

		const calls: string[] = [];
		const out = materialize(
			node("action", { spec: { type: "server", needs: ["form"] } }, "save"),
			BASE,
		);
		const handler = opts(out).handler as (ctx: ClientActionContext) => Promise<void>;

		await handler(
			fakeCtx({
				client,
				form: {
					initial: { title: "Old" },
					data: { title: "New" },
					isDirty: true,
					isValid: true,
					changedFields: ["title"],
					fieldErrors: {},
					set: () => {},
					reset: () => calls.push("reset"),
					setFieldError: () => {},
				},
				modal: { close: () => calls.push("closeModal"), closeAll: () => {} },
			}),
		);

		expect(calls.indexOf("reset")).toBe(0);
		expect(calls.indexOf("closeModal")).toBe(1);
	});

	it("does NOT reset the form when the action never consumed form data", async () => {
		// A row/page server action on a page that also renders a form must not
		// wipe the user's unsaved input on success — only actions whose needs
		// include "form" mark the form clean.
		const client = {
			post: async () => ({ effects: [] }),
		} as unknown as AdminClient;

		const calls: string[] = [];
		const out = materialize(
			node("action", { spec: { type: "server", needs: ["row"] } }, "rowThing"),
			BASE,
		);
		const handler = opts(out).handler as (ctx: ClientActionContext) => Promise<void>;

		await handler(
			fakeCtx({
				client,
				row: { id: "1" },
				form: {
					initial: { title: "Old" },
					data: { title: "New" },
					isDirty: true,
					isValid: true,
					changedFields: ["title"],
					fieldErrors: {},
					set: () => {},
					reset: () => calls.push("reset"),
					setFieldError: () => {},
				},
			}),
		);

		expect(calls).not.toContain("reset");
	});

	// Audit 5.20: a server action that catches a ValidationException and
	// returns Effects::haltModal(...) (a 200 with effects, not a thrown
	// error) means the modal stays open so the user can fix their input —
	// resetting the form right before that banner renders would erase what
	// they typed.
	it("does NOT reset the form when the response carries a haltModal effect, even though needs includes form", async () => {
		const client = {
			post: async () => ({ effects: [{ kind: "haltModal", message: "Name already taken" }] }),
		} as unknown as AdminClient;

		const calls: string[] = [];
		const out = materialize(
			node("action", { spec: { type: "server", needs: ["form"] } }, "save"),
			BASE,
		);
		const handler = opts(out).handler as (ctx: ClientActionContext) => Promise<void>;

		await handler(
			fakeCtx({
				client,
				form: {
					initial: {},
					data: { title: "My unsaved input" },
					isDirty: true,
					isValid: true,
					changedFields: ["title"],
					fieldErrors: {},
					set: () => {},
					reset: () => calls.push("reset"),
					setFieldError: () => {},
				},
			}),
		);

		expect(calls).not.toContain("reset");
	});

	it("still resets the form on a plain success (no haltModal) when needs includes form", async () => {
		const client = {
			post: async () => ({ effects: [{ kind: "closeModal" }] }),
		} as unknown as AdminClient;

		const calls: string[] = [];
		const out = materialize(
			node("action", { spec: { type: "server", needs: ["form"] } }, "save"),
			BASE,
		);
		const handler = opts(out).handler as (ctx: ClientActionContext) => Promise<void>;

		await handler(
			fakeCtx({
				client,
				form: {
					initial: {},
					data: { title: "Saved" },
					isDirty: true,
					isValid: true,
					changedFields: ["title"],
					fieldErrors: {},
					set: () => {},
					reset: () => calls.push("reset"),
					setFieldError: () => {},
				},
			}),
		);

		expect(calls).toContain("reset");
	});

	it("serializes upload preview objects for server actions that need form data", async () => {
		registerFields();
		const calls: { path: string; body: unknown }[] = [];
		const client = {
			post: async (path: string, body: unknown) => {
				calls.push({ path, body });
				return { effects: [] };
			},
		} as unknown as AdminClient;
		const form = materialize(
			node(
				"form",
				{
					name: "post",
					children: [
						node("upload", { label: "Cover" }, "cover"),
						node("action", { spec: { type: "server", needs: ["form"] } }, "save"),
					],
				},
				"post",
			),
			BASE,
		);
		const children = opts(form).children as StructureNode[];
		const save = children.find((child) => child.name === "save") as StructureNode;
		const handler = opts(save).handler as (ctx: ClientActionContext) => Promise<void>;

		await handler(
			fakeCtx({
				client,
				form: {
					initial: {},
					data: { cover: { path: "uploads/a.png", url: "/storage/uploads/a.png" } },
					isDirty: true,
					isValid: true,
					changedFields: ["cover"],
					fieldErrors: {},
					set: () => {},
					reset: () => {},
					setFieldError: () => {},
				},
			}),
		);

		expect(calls[0]?.path).toBe("/admin/posts/actions/save");
		expect(calls[0]?.body).toEqual({
			payload: { form: { cover: "uploads/a.png" }, params: {} },
		});
	});

	it("wraps a confirmed server action into a modal with a confirm button", () => {
		const out = materialize(
			node(
				"action",
				{
					label: "Delete",
					color: "danger",
					confirm: { title: "Really?" },
					spec: { type: "server", needs: [] },
				},
				"delete",
			),
			BASE,
		);
		const modal = opts(out).modal as {
			title: string;
			body: { options: { children: { options: { handler: unknown; label: string } }[] } };
		};
		expect(modal.title).toBe("Really?");
		expect(opts(out).handler).toBeUndefined();
		const confirmButton = modal.body.options.children[0];
		expect(confirmButton?.options.label).toBe("Delete");
		expect(typeof confirmButton?.options.handler).toBe("function");
	});

	it("keeps a confirmed action modal open when the response carries haltModal", async () => {
		const client = {
			post: async () => ({ effects: [{ kind: "haltModal", message: "Validation failed" }] }),
		} as unknown as AdminClient;
		const calls: string[] = [];
		const out = materialize(
			node(
				"action",
				{
					confirm: { title: "Really?" },
					spec: { type: "server", needs: ["form"] },
				},
				"save",
			),
			BASE,
		);
		const modal = opts(out).modal as {
			body: { options: { children: { options: { handler: unknown } }[] } };
		};
		const handler = modal.body.options.children[0]?.options.handler as (
			ctx: ClientActionContext,
		) => Promise<void>;

		await handler(
			fakeCtx({
				client,
				form: {
					initial: {},
					data: { title: "Unsaved" },
					isDirty: true,
					isValid: true,
					changedFields: ["title"],
					fieldErrors: {},
					set: () => {},
					reset: () => calls.push("reset"),
					setFieldError: () => {},
				},
				modal: {
					close: () => calls.push("close"),
					closeAll: () => {},
					halt: (message) => calls.push(`halt:${message}`),
				},
			}),
		);

		expect(calls).toEqual(["halt:Validation failed"]);
	});

	it("translates the fallback label for an unlabeled confirm button", () => {
		const out = materialize(
			node(
				"action",
				{
					confirm: { title: "Really?" },
					spec: { type: "server", needs: [] },
				},
				"delete",
			),
			{ ...BASE, t: (key) => `translated:${key}` },
		);
		const modal = opts(out).modal as {
			body: { options: { children: { options: { label: string } }[] } };
		};

		expect(modal.body.options.children[0]?.options.label).toBe("translated:action.confirm");
	});
});

describe("materialize form", () => {
	const form = node(
		"form",
		{
			name: "post",
			children: [
				node("text", { label: "Title", constraints: { required: true, max: 5 } }, "title"),
				node("action", { spec: { type: "submit" } }, "save"),
			],
		},
		"post",
	);

	it("resolves initial data from page props, not the network", async () => {
		const out = materialize(form, { ...BASE, data: { post: { title: "Hi" } } });
		const query = opts(out).query as () => Promise<unknown>;
		expect(await query()).toEqual({ title: "Hi" });
	});

	it("compiles field constraints into a blur-validation schema", () => {
		const out = materialize(form, { ...BASE, data: {} });
		const schema = opts(out).schema as { parse: (i: unknown) => unknown };
		expect(() => schema.parse({ title: "toolong" })).toThrow();
		expect(schema.parse({ title: "ok" })).toEqual({ title: "ok" });
	});

	it("checks a number field as numeric even without declared constraints", () => {
		const schema = schemaOf(node("form", { children: [node("number", {}, "price")] }));
		expect(issuesOf(schema, { price: "1 2" })).toEqual([
			{ path: ["price"], message: "validation.numeric" },
		]);
		expect(issuesOf(schema, { price: 12.5 })).toEqual([]);
		expect(issuesOf(schema, { price: null })).toEqual([]);
	});

	it("validates required richtext against the content it submits", () => {
		const schema = schemaOf(
			node("form", {
				children: [
					node(
						"richtext",
						{ translatable: true, constraints: { required: true } },
						"body",
					),
				],
			}),
		);
		const state = (children: unknown[]) => ({ root: { type: "root", children } });
		expect(issuesOf(schema, { body: { en: state([{ type: "heading" }]) } })).toEqual([
			{ path: ["body", "en"], message: "validation.required" },
		]);
		expect(issuesOf(schema, { body: { en: state([{ type: "embed" }]) } })).toEqual([]);
	});

	it("applies required and size constraints to a translatable field's default-locale value", () => {
		const translatable = node(
			"form",
			{
				children: [
					node(
						"text",
						{ translatable: true, constraints: { required: true, min: 3, max: 20 } },
						"title",
					),
				],
			},
			"post",
		);
		const out = materialize(translatable, { ...BASE, data: {} });
		const schema = opts(out).schema as { parse: (i: unknown) => unknown };
		const messages = (input: unknown): string[] => {
			try {
				schema.parse(input);
				return [];
			} catch (error) {
				return (error as { issues: { message: string }[] }).issues.map(
					(issue) => issue.message,
				);
			}
		};

		expect(messages({ title: { en: "", uk: "Ukrainian" } })).toEqual(["validation.required"]);
		expect(messages({ title: { en: "ab", uk: "" } })).toEqual(["validation.min:3"]);
		expect(messages({ title: { en: "x".repeat(21), uk: "" } })).toEqual(["validation.max:20"]);
		expect(schema.parse({ title: { en: "valid", uk: "" } })).toEqual({
			title: { en: "valid", uk: "" },
		});

		const ukOut = materialize(translatable, {
			...BASE,
			data: {},
			defaultContentLocale: "uk",
		});
		const ukSchema = opts(ukOut).schema as { parse: (i: unknown) => unknown };
		expect(ukSchema.parse({ title: { en: "", uk: "valid" } })).toEqual({
			title: { en: "", uk: "valid" },
		});
		expect(() => ukSchema.parse({ title: { en: "valid", uk: "" } })).toThrow();
	});

	it("validates fields inside tabs[].body like direct children, translatable under the default locale", () => {
		// The cms page editor shape: name/slug live in a General tab, type
		// outside. Server rules reach both; the client schema must too.
		const tabbed = node(
			"form",
			{
				children: [
					node("tabs", {
						tabs: [
							{
								label: "General",
								body: node("stack", {
									children: [
										node(
											"text",
											{ translatable: true, constraints: { required: true } },
											"name",
										),
									],
								}),
							},
						],
					}),
					node("text", { constraints: { required: true } }, "type"),
				],
			},
			"pageEditor",
		);
		const schema = schemaOf(tabbed);

		expect(issuesOf(schema, { name: { en: "" }, type: "page" })).toEqual([
			{ path: ["name", "en"], message: "validation.required" },
		]);
		expect(issuesOf(schema, { name: { en: "" }, type: "" })).toEqual([
			{ path: ["name", "en"], message: "validation.required" },
			{ path: ["type"], message: "validation.required" },
		]);
		expect(issuesOf(schema, { name: { en: "Home" }, type: "page" })).toEqual([]);
	});

	it("keys repeater sub-field constraints per row, like the server's items.*.name rules", () => {
		const withRepeater = node(
			"form",
			{
				children: [
					node(
						"repeater",
						{ fields: [node("text", { constraints: { required: true } }, "name")] },
						"items",
					),
				],
			},
			"post",
		);
		const schema = schemaOf(withRepeater);

		expect(issuesOf(schema, { items: [{ name: "" }, { name: "x" }, {}] })).toEqual([
			{ path: ["items", "0", "name"], message: "validation.required" },
			{ path: ["items", "2", "name"], message: "validation.required" },
		]);
		// Bare "name" at the root is not the sub-field — it must not be flagged.
		expect(issuesOf(schema, { items: [{ name: "ok" }], name: "" })).toEqual([]);
		expect(issuesOf(schema, { items: [] })).toEqual([]);
		expect(issuesOf(schema, {})).toEqual([]);
	});

	it("leaves a translatable repeater's sub-fields out, as RuleWalker does", () => {
		// The value is a locale map of rows; the server collects no per-row
		// rules for it, so the client must not invent them.
		const translatableRepeater = node(
			"form",
			{
				children: [
					node(
						"repeater",
						{
							translatable: true,
							fields: [node("text", { constraints: { required: true } }, "name")],
						},
						"items",
					),
				],
			},
			"post",
		);
		const schema = schemaOf(translatableRepeater);

		expect(issuesOf(schema, { items: { en: [{ name: "" }] } })).toEqual([]);
	});

	it("keeps a select's create mini-form constraints out of the parent schema", () => {
		// create.fields is its own form with its own controller and server
		// validation; folding it in would block Save on a field the parent
		// form never carries.
		const withCreate = node(
			"form",
			{
				children: [
					node(
						"select",
						{
							options: [],
							create: {
								fields: [
									node("text", { constraints: { required: true } }, "title"),
								],
							},
						},
						"category",
					),
				],
			},
			"post",
		);

		expect(issuesOf(schemaOf(withCreate), { category: "1" })).toEqual([]);
	});

	it("flags the submit action's bag so the button can render type=submit", () => {
		const mixed = node(
			"form",
			{
				name: "post",
				children: [
					node("text", {}, "title"),
					node("action", { spec: { type: "visit", href: "/admin" } }, "back"),
					node("action", { spec: { type: "submit" } }, "save"),
				],
			},
			"post",
		);
		const out = materialize(mixed, { ...BASE, data: {} });
		const children = opts(out).children as StructureNode[];
		const back = children.find((c) => c.name === "back") as StructureNode;
		const save = children.find((c) => c.name === "save") as StructureNode;
		expect(opts(save).isSubmit).toBe(true);
		expect(opts(back).isSubmit).toBeUndefined();
	});

	it("commits submitted values before resolving without rolling back to stale initial data", async () => {
		postImpl = (_url, _data, options) => {
			options.onSuccess?.({ flash: {} });
		};

		const resets: unknown[] = [];
		const out = materialize(form, { ...BASE, data: {} });
		const children = opts(out).children as StructureNode[];
		const save = children.find((c) => c.name === "save") as StructureNode;
		const handler = opts(save).handler as (ctx: ClientActionContext) => Promise<void>;

		await handler(
			fakeCtx({
				form: {
					initial: { title: "Old" },
					data: { title: "New" },
					isDirty: true,
					isValid: true,
					changedFields: ["title"],
					fieldErrors: {},
					set: () => {},
					reset: (values) => resets.push(values),
					setFieldError: () => {},
				},
			}),
		);

		expect(resets).toEqual([{ title: "New" }]);
	});
});

describe("materialize chart", () => {
	it("preserves static data without injecting a query", () => {
		const data = [{ month: "Jan", count: 3 }];
		const out = materialize(node("chart:line", { data, xKey: "month" }, "byMonth"), BASE);

		expect(opts(out).data).toEqual(data);
		expect(opts(out).query).toBeUndefined();
	});

	it("queries the data endpoint without params for a zero-param chart", async () => {
		let captured = null as { path: string; query: unknown } | null;
		const client = {
			get: async (path: string, query: unknown) => {
				captured = { path, query };
				return { data: [{ x: 1 }] };
			},
		} as unknown as AdminClient;

		const out = materialize(node("chart:bar", { source: "byMonth" }, "byMonth"), BASE);
		const query = opts(out).query as (
			ctx: ClientActionContext,
			params?: Record<string, string>,
		) => Promise<unknown>;
		await query(fakeCtx({ client }));

		expect(captured?.path).toBe("/admin/posts/data/byMonth");
		expect(captured?.query).toEqual({});
	});

	it("passes declared param values as query args to the data endpoint", async () => {
		let captured = null as { path: string; query: unknown } | null;
		const client = {
			get: async (path: string, query: unknown) => {
				captured = { path, query };
				return { data: [] };
			},
		} as unknown as AdminClient;

		const out = materialize(node("chart:bar", { source: "byInterval" }, "byInterval"), BASE);
		const query = opts(out).query as (
			ctx: ClientActionContext,
			params?: Record<string, string>,
		) => Promise<unknown>;
		await query(fakeCtx({ client }), { interval: "month", from: "2024-01-01" });

		expect(captured?.path).toBe("/admin/posts/data/byInterval");
		expect(captured?.query).toEqual({ interval: "month", from: "2024-01-01" });
	});
});

describe("materialize stat", () => {
	it("injects a query hitting the encoded data endpoint when source is present", async () => {
		let captured = null as string | null;
		const client = {
			get: async (path: string) => {
				captured = path;
				return { data: { value: 7 } };
			},
		} as unknown as AdminClient;

		const out = materialize(
			node("stat", { label: "Active users", value: 5, poll: 10, source: "Active users" }),
			BASE,
		);
		const query = opts(out).query as (ctx: ClientActionContext) => Promise<unknown>;
		const result = await query(fakeCtx({ client }));

		expect(captured).toBe("/admin/posts/data/Active%20users");
		expect(result).toEqual({ value: 7 });
	});

	it("leaves a stat without source untouched (no query injected)", () => {
		const out = materialize(node("stat", { label: "Plain", value: 5 }), BASE);

		expect(opts(out).query).toBeUndefined();
		expect(opts(out).value).toBe(5);
	});
});

describe("materialize table", () => {
	it("queries the page-scoped endpoint with list params and unwraps the envelope", async () => {
		let captured = null as { path: string; query: unknown } | null;
		const client = {
			get: async (path: string, query: unknown) => {
				captured = { path, query };
				return { data: { data: [{ id: 1 }], total: 1 } };
			},
		} as unknown as AdminClient;

		const out = materialize(
			node("table", { columns: [{ name: "title" }], rowActions: [] }, "posts"),
			BASE,
		);
		const query = opts(out).query as (ctx: ClientActionContext) => Promise<unknown>;
		const result = await query(
			fakeCtx({
				client,
				table: {
					rows: [],
					selectedIds: [],
					queryParams: { page: 2, sort: "title:desc", filters: { published: 1 } },
					refresh: () => {},
					setQuery: () => {},
				},
			}),
		);

		expect(captured?.path).toBe("/admin/posts/tables/posts");
		expect(captured?.query).toMatchObject({
			page: 2,
			sort: "title",
			dir: "desc",
			"filters[published]": 1,
		});
		expect(result).toEqual({ data: [{ id: 1 }], total: 1 });
	});

	it("injects a reorderRows closure that posts the id order with the page offset and unwraps effects", async () => {
		let captured = null as { path: string; body: unknown } | null;
		const client = {
			post: async (path: string, body: unknown) => {
				captured = { path, body };
				return { effects: [{ kind: "refreshTable", table: "posts" }] };
			},
		} as unknown as AdminClient;

		const out = materialize(node("table", { columns: [{ name: "title" }] }, "posts"), BASE);
		const reorderRows = opts(out).reorderRows as (
			ctx: ClientActionContext,
			ids: string[],
			offset: number,
		) => Promise<unknown>;
		const effects = await reorderRows(fakeCtx({ client }), ["3", "1", "2"], 25);

		expect(captured?.path).toBe("/admin/posts/tables/posts/reorder");
		expect(captured?.body).toEqual({ ids: ["3", "1", "2"], offset: 25 });
		expect(effects).toEqual([{ kind: "refreshTable", table: "posts" }]);
	});
});

describe("materialize upload", () => {
	it("injects an upload closure that posts the file to the page-scoped endpoint", async () => {
		let captured = null as { path: string; formData: FormData } | null;
		const client = {
			upload: async (path: string, formData: FormData) => {
				captured = { path, formData };
				return { data: { path: "u1", url: "/u/u1" } };
			},
		} as unknown as AdminClient;

		const out = materialize(node("upload", { accept: "image/*" }, "cover"), BASE);
		const upload = opts(out).upload as (
			ctx: ClientActionContext,
			file: File,
			signal?: AbortSignal,
		) => Promise<unknown>;
		const file = new File(["x"], "pic.png", { type: "image/png" });
		const result = await upload(fakeCtx({ client }), file);

		expect(captured?.path).toBe("/admin/posts/uploads/cover");
		expect(captured?.formData.get("file")).toBe(file);
		expect(result).toEqual({ data: { path: "u1", url: "/u/u1" } });
	});

	it("preserves passthrough options alongside the injected closure", () => {
		const out = materialize(node("upload", { accept: "image/*", maxSize: 100 }, "cover"), BASE);
		expect(opts(out).accept).toBe("image/*");
		expect(opts(out).maxSize).toBe(100);
		expect(typeof opts(out).upload).toBe("function");
	});
});
