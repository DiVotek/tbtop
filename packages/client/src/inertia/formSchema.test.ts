import { describe, expect, it } from "bun:test";
import { registerFields } from "../render/registerFields";
import type { FormSchema, StructureNode } from "../structure/types";
import { materialize } from "./materialize";

// collectFormFields tells fields from layout through the block registry.
registerFields();

type Bag = Record<string, unknown>;

function node(kind: string, options: Bag, name?: string, meta: Bag = {}): StructureNode {
	return { kind, options, meta, ...(name ? { name } : {}) } as StructureNode;
}

function schemaOf(...children: StructureNode[]): FormSchema {
	const form = materialize(node("form", { children }, "page"), {
		basePath: "/admin/pages",
		data: {},
		defaultContentLocale: "en",
	});
	return (form.options as { schema: FormSchema }).schema;
}

function issuesOf(schema: FormSchema, input: unknown): { path: string[]; message: string }[] {
	try {
		schema.parse(input);
		return [];
	} catch (error) {
		return (error as { issues: { path: string[]; message: string }[] }).issues;
	}
}

const neq = (field: string, value: unknown) => ({ hiddenIf: { op: "neq", field, value } });

/** Two subtypes' sections, as tbtop/cms builds them: only the picked one shows. */
function subtypeForm(): FormSchema {
	return schemaOf(
		node("select", { options: [] }, "subtype"),
		node(
			"section",
			{ children: [node("textarea", {}, "field_a__solution")] },
			undefined,
			neq("subtype", "a"),
		),
		node(
			"section",
			{
				children: [
					node(
						"select",
						{ multiple: true, label: "Solution", constraints: { max: 1 } },
						"field_b__solution",
					),
				],
			},
			undefined,
			neq("subtype", "b"),
		),
	);
}

describe("form schema: fields hidden by hiddenIf", () => {
	it("skips a field whose enclosing section is hidden", () => {
		const data = {
			subtype: "a",
			field_a__solution: "long text",
			field_b__solution: "long text",
		};
		expect(issuesOf(subtypeForm(), data)).toEqual([]);
	});

	it("still checks the same field once its section shows", () => {
		const data = { subtype: "b", field_b__solution: ["1", "2"] };
		expect(issuesOf(subtypeForm(), data)).toEqual([
			{ path: ["field_b__solution"], message: "validation.max:1" },
		]);
	});

	it("skips a field hidden by its own hiddenIf and a static hidden one", () => {
		const schema = schemaOf(
			node("boolean", {}, "has_vat"),
			node("text", { constraints: { required: true } }, "vat", neq("has_vat", true)),
			node("text", { constraints: { required: true } }, "legacy", { hidden: true }),
		);
		expect(issuesOf(schema, { has_vat: false })).toEqual([]);
		expect(issuesOf(schema, { has_vat: true })).toEqual([
			{ path: ["vat"], message: "validation.required" },
		]);
	});

	it("evaluates a repeater sub-field's hiddenIf against its own row", () => {
		const schema = schemaOf(
			node(
				"repeater",
				{
					fields: [
						node("text", {}, "kind"),
						node(
							"text",
							{ constraints: { required: true } },
							"url",
							neq("kind", "link"),
						),
					],
				},
				"items",
			),
		);
		const data = { items: [{ kind: "text" }, { kind: "link" }] };
		expect(issuesOf(schema, data)).toEqual([
			{ path: ["items", "1", "url"], message: "validation.required" },
		]);
	});

	it("names errors that sit on hidden fields, with their label", () => {
		const data = { subtype: "a", field_b__solution: "long text" };
		const errors = { field_b__solution: "Too long", subtype: "Invalid" };
		expect(subtypeForm().hiddenErrors?.(data, errors)).toEqual([
			{ name: "field_b__solution", label: "Solution", message: "Too long" },
		]);
	});
});
