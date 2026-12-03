import { describe, expect, it } from "bun:test";
import type { AdminClient } from "../data/client";
import type { ClientActionContext, StructureNode } from "../structure/types";
import { materialize } from "./materialize";

function node(kind: string, options: Record<string, unknown>, name?: string): StructureNode {
	return { kind, options, meta: {}, ...(name ? { name } : {}) } as StructureNode;
}

interface PostCall {
	url: string;
	body: unknown;
}

function ctxPosting(response: unknown, calls: PostCall[]): ClientActionContext {
	return {
		client: {
			post: (url: string, body: unknown) => {
				calls.push({ url, body });
				return Promise.resolve(response);
			},
		} as unknown as AdminClient,
		user: null,
		params: {},
		navigate: () => {},
		notify: () => {},
		t: (k) => k,
	};
}

const BASE = { basePath: "/admin/posts", data: {} };

type QueryFn = (
	ctx: ClientActionContext,
	search: string,
	deps?: Record<string, string>,
) => Promise<unknown>;

type LoadFn = (
	ctx: ClientActionContext,
	value: string,
	deps?: Record<string, string>,
) => Promise<unknown>;

type MultiLoadFn = (
	ctx: ClientActionContext,
	values: string[],
	deps?: Record<string, string>,
) => Promise<unknown>;

function selectOpts(async: boolean): Record<string, unknown> {
	return materialize(node("select", { label: "Author", async }, "author_id"), BASE)
		.options as Record<string, unknown>;
}

function multiSelectOpts(): Record<string, unknown> {
	return materialize(node("select", { label: "Tags", async: true, multiple: true }, "tags"), BASE)
		.options as Record<string, unknown>;
}

describe("Materialize: select-options endpoint", () => {
	it("Materialize: an async select gets a query bound to the select-options endpoint", async () => {
		const calls: PostCall[] = [];
		const opts = selectOpts(true);

		const rows = await (opts.query as QueryFn)(
			ctxPosting({ options: [{ value: "1", label: "Alice" }] }, calls),
			"ali",
			{ team: "7" },
		);

		expect(calls).toEqual([
			{
				url: "/admin/posts/select-options/author_id",
				body: { search: "ali", deps: { team: "7" } },
			},
		]);
		expect(rows).toEqual([{ value: "1", label: "Alice" }]);
	});

	it("Materialize: an async select resolves a stored value through onLoad", async () => {
		const calls: PostCall[] = [];
		const opts = selectOpts(true);

		const option = await (opts.onLoad as LoadFn)(
			ctxPosting({ option: { value: "2", label: "Bob" } }, calls),
			"2",
		);

		expect(calls[0]?.body).toEqual({ value: "2", deps: undefined });
		expect(option).toEqual({ value: "2", label: "Bob" });
	});

	it("Materialize: onLoad rejects when the server resolves nothing", async () => {
		const opts = selectOpts(true);

		const attempt = (opts.onLoad as LoadFn)(ctxPosting({ option: null }, []), "999");

		expect(attempt).rejects.toThrow("not found");
	});

	// useMultiResolvedLabels hands onLoad the whole id list and expects a list of
	// rows back; the single-value bag posted {value: ids} and parsed one row,
	// which left a multiple() select stuck on its loading skeleton.
	it("Materialize: an async multiple select resolves its stored list through onLoad", async () => {
		const calls: PostCall[] = [];
		const opts = multiSelectOpts();

		const rows = await (opts.onLoad as MultiLoadFn)(
			ctxPosting(
				{
					options: [
						{ value: "t1", label: "Laravel" },
						{ value: "t2", label: "React" },
					],
				},
				calls,
			),
			["t1", "t2"],
		);

		expect(calls).toEqual([
			{
				url: "/admin/posts/select-options/tags",
				body: { values: ["t1", "t2"], deps: undefined },
			},
		]);
		expect(rows).toEqual([
			{ value: "t1", label: "Laravel" },
			{ value: "t2", label: "React" },
		]);
	});

	it("Materialize: an async multiple select still searches through query", async () => {
		const calls: PostCall[] = [];
		const opts = multiSelectOpts();

		const rows = await (opts.query as QueryFn)(
			ctxPosting({ options: [{ value: "t2", label: "React" }] }, calls),
			"rea",
		);

		expect(calls[0]?.body).toEqual({ search: "rea", deps: undefined });
		expect(rows).toEqual([{ value: "t2", label: "React" }]);
	});

	// A static select must keep rendering from its wire `options` array; injecting
	// a query would flip it to the async branch and blank the list.
	it("Materialize: a select without the async flag gets no query", () => {
		const opts = selectOpts(false);

		expect(opts.query).toBeUndefined();
		expect(opts.onLoad).toBeUndefined();
	});
});

describe("field endpoints inside a repeater", () => {
	const rowField = (kind: string, name: string, options: Record<string, unknown> = {}) =>
		node(kind, { label: name, ...options }, name);
	const tree = (repeater: string) =>
		node(
			"repeater",
			{
				fields: [
					rowField("select", "products", { async: true, multiple: true }),
					rowField("relation", "author"),
					rowField("upload", "file"),
				],
			},
			repeater,
		);

	function rowFields(root: StructureNode): [StructureNode, StructureNode, StructureNode] {
		return (root.options as { fields: [StructureNode, StructureNode, StructureNode] }).fields;
	}

	it("name the field by its path below the repeater, so same-named fields of two repeaters stay apart", async () => {
		const calls: PostCall[] = [];
		const ctx = ctxPosting({ options: [] }, calls);
		const [first] = rowFields(materialize(tree("block_a_rows"), BASE));
		const [second] = rowFields(materialize(tree("block_b_rows"), BASE));
		await ((first.options as Record<string, unknown>).query as QueryFn)(ctx, "");
		await ((second.options as Record<string, unknown>).query as QueryFn)(ctx, "");
		expect(calls.map((c) => c.url)).toEqual([
			"/admin/posts/select-options/block_a_rows.products",
			"/admin/posts/select-options/block_b_rows.products",
		]);
		expect(first.name).toBe("products");
	});

	it("keep the path through nested repeaters, for a relation search and an upload too", async () => {
		const calls: PostCall[] = [];
		const ctx = ctxPosting({ options: [] }, calls);
		const outer = node("repeater", { fields: [tree("inner")] }, "outer");
		const [inner] = rowFields(materialize(outer, BASE)) as unknown as [StructureNode];
		const [, relation, upload] = rowFields(inner);
		await ((relation.options as Record<string, unknown>).query as QueryFn)(ctx, "");
		expect(calls[0]?.url).toBe("/admin/posts/relation-search/outer.inner.author");
		expect(relation.name).toBe("author");
		expect(upload.name).toBe("file");
	});

	it("leave a top-level field's endpoint at its bare name", async () => {
		const calls: PostCall[] = [];
		const opts = selectOpts(true);
		await (opts.query as QueryFn)(ctxPosting({ options: [] }, calls), "");
		expect(calls[0]?.url).toBe("/admin/posts/select-options/author_id");
	});
});
