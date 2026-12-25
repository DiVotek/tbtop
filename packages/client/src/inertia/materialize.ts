import type { Translate } from "../i18n/i18n";
import type {
	ActionConfig,
	ClientActionContext,
	NodeMeta,
	StructureNode,
} from "../structure/types";
import { bindAutosave } from "./bindAutosave";
import { collectFormFields } from "./collectConstraints";
import { type ConditionAst, compileCondition } from "./conditionCompiler";
import { compileFormSchema } from "./formSchema";
import { materializeActionOptions } from "./materializeActions";
import { routed, rowCtx } from "./materializeFieldPath";
import { materializeChart, materializeStat, selectOptionsEndpoint } from "./materializeHelpers";
import { materializeLiveRegion } from "./materializeLiveRegion";
import { bindRegisteredKind, materializeNamedField } from "./materializeRegisteredKind";
import { actionBags, materializeTable } from "./materializeTable";

type Bag = Record<string, unknown>;

export interface MaterializeInput {
	basePath: string;
	data: Record<string, Bag>;
	defaultContentLocale?: string;
	t?: Translate;
}

interface WalkCtx extends MaterializeInput {
	formName?: string;
	formNode?: StructureNode;
	filterTableName?: string;
	/** The enclosing repeaters' names, dotted ("rows."); see materializeFieldPath. */
	fieldPrefix?: string;
}

/**
 * Turns the server-authored JSON structure into the node shapes the
 * ported render blocks expect: query/handler functions are generated
 * against the page-scoped endpoints, never sent over the wire.
 */
export function materialize(root: StructureNode, input: MaterializeInput): StructureNode {
	return walk(root, { ...input });
}

/**
 * Materializes a flat list of wire action nodes (e.g. Page::headerActions())
 * into the ActionConfig bags ActionBlock expects. Same walk() path table
 * headerActions use internally, exposed for page-level (non-table) action lists.
 */
export function materializeActionList(
	nodes: StructureNode[],
	input: MaterializeInput,
): ActionConfig[] {
	return actionBags(nodes, (n) => walk(n, { ...input }));
}

// Leaf kinds whose only materialization is binding a page-scoped endpoint.
const ENDPOINT_BOUND_KINDS: Record<
	string,
	(node: StructureNode, basePath: string) => StructureNode
> = {
	stat: materializeStat,
};

function walk(node: StructureNode, ctx: WalkCtx): StructureNode {
	const meta = compileMeta(node.meta);
	if (node.kind === "action") {
		return { ...node, meta, options: actionOptions(node, ctx) };
	}
	if (node.kind === "form") {
		return materializeForm({ ...node, meta }, ctx);
	}
	if (node.kind === "table") {
		return materializeTable(
			{ ...node, meta },
			{
				basePath: ctx.basePath,
				walk: (n) => walk(n, ctx),
				walkFilter: (n) => walk(n, { ...ctx, filterTableName: node.name }),
			},
		);
	}
	if (node.kind.startsWith("chart:")) {
		return materializeChart({ ...node, meta }, ctx.basePath);
	}
	if (node.kind === "liveRegion") {
		return materializeLiveRegion(
			{ ...node, meta },
			{ basePath: ctx.basePath, walk: (n) => walk(n, ctx) },
		);
	}
	const endpointBound = ENDPOINT_BOUND_KINDS[node.kind];
	if (endpointBound) {
		return endpointBound({ ...node, meta }, ctx.basePath);
	}
	if (node.kind === "select" && node.name) {
		return { ...materializeSelect(routed(node, meta, ctx), ctx), name: node.name };
	}
	const named = materializeNamedField(routed(node, meta, ctx), meta, ctx.basePath);
	if (named) {
		return { ...named, name: node.name, options: walkChildren(named.options as Bag, ctx) };
	}
	const bound = bindRegisteredKind({ ...node, meta }, ctx.basePath);
	return { ...bound, options: walkChildren(bound.options as Bag, rowCtx(node, ctx)) };
}

/**
 * Compiles wire-format hiddenIf / disabledIf / requiredIf ASTs into ConditionFn.
 * Leaves all other meta keys intact.
 */
function compileMeta(raw: NodeMeta): NodeMeta {
	const meta = { ...raw } as NodeMeta & Record<string, unknown>;
	const rawHiddenIf = (raw as Record<string, unknown>).hiddenIf;
	const rawDisabledIf = (raw as Record<string, unknown>).disabledIf;
	const rawRequiredIf = (raw as Record<string, unknown>).requiredIf;
	if (rawHiddenIf !== undefined && typeof rawHiddenIf !== "function") {
		meta.hidden = compileCondition(rawHiddenIf as ConditionAst);
	}
	if (rawDisabledIf !== undefined && typeof rawDisabledIf !== "function") {
		meta.disabled = compileCondition(rawDisabledIf as ConditionAst);
	}
	if (rawRequiredIf !== undefined && typeof rawRequiredIf !== "function") {
		meta.required = compileCondition(rawRequiredIf as ConditionAst);
	}
	return meta;
}

function actionOptions(node: StructureNode, ctx: WalkCtx): Bag {
	return materializeActionOptions(node, {
		basePath: ctx.basePath,
		formName: ctx.formName,
		formNode: ctx.formNode,
		materializeNode: (child) => walk(child, ctx),
		t: ctx.t,
	});
}

/** Richtext embed fields render as a form in the embed modal, so they compile like any form's. */
function walkEmbeds(next: Bag, ctx: WalkCtx): void {
	if (!Array.isArray(next.embeds)) {
		return;
	}
	next.embeds = next.embeds.map((e) => {
		const embed = e as Bag;
		const fields = Array.isArray(embed.fields) ? embed.fields : [];
		return { ...embed, fields: fields.map((f) => walk(f as StructureNode, ctx)) };
	});
}

/**
 * Option keys holding a plain list of nodes: layout children, repeater
 * sub-fields and table filter fields (so their hiddenIf/disabledIf compiles),
 * and a section's header actions (so they bind endpoint and formName). Only
 * entries that are nodes are walked: a consumer block may use `actions` for
 * its own plain objects.
 */
const NODE_LIST_KEYS = ["children", "fields", "filters", "actions"] as const;

function walkChildren(options: Bag, ctx: WalkCtx): Bag {
	const next = { ...options };
	for (const key of NODE_LIST_KEYS) {
		const list = next[key];
		if (Array.isArray(list)) {
			next[key] = list.map((n) => (isStructureNode(n) ? walk(n, ctx) : n));
		}
	}
	if (isStructureNode(next.prefix)) {
		next.prefix = walk(next.prefix, ctx);
	}
	if (isStructureNode(next.suffix)) {
		next.suffix = walk(next.suffix, ctx);
	}
	if (Array.isArray(next.tabs)) {
		next.tabs = next.tabs.map((tab) => {
			const t = tab as { label: string; body: StructureNode };
			return { ...t, body: walk(t.body, ctx) };
		});
	}
	walkEmbeds(next, ctx);
	// Walk select create mini-form fields so hiddenIf/disabledIf is compiled.
	if (next.create !== null && typeof next.create === "object") {
		const create = next.create as Bag;
		if (Array.isArray(create.fields)) {
			next.create = {
				...create,
				fields: create.fields.map((f) => walk(f as StructureNode, ctx)),
			};
		}
	}
	return next;
}

function isStructureNode(value: unknown): value is StructureNode {
	return value !== null && typeof value === "object" && typeof (value as Bag).kind === "string";
}

function materializeForm(node: StructureNode, ctx: WalkCtx): StructureNode {
	const name = node.name ?? "";
	const formCtx: WalkCtx = { ...ctx, formName: name, formNode: node };
	const options = walkChildren(node.options as Bag, formCtx);
	const record = ctx.data[name] ?? {};
	const fields = collectFormFields(node, ctx.defaultContentLocale);
	return {
		...node,
		options: {
			...options,
			formName: name,
			query: () => Promise.resolve(record),
			schema: compileFormSchema(fields),
			autosave: bindAutosave(node, ctx.basePath),
		},
	};
}

function materializeSelect(node: StructureNode, ctx: WalkCtx): StructureNode {
	const walked = walkChildren(node.options as Bag, ctx);
	const opts = selectOptionsEndpoint(node, walked, {
		basePath: ctx.basePath,
		tableName: ctx.filterTableName,
	});
	const create = opts.create as Bag | undefined;
	if (!create) {
		return { ...node, options: opts };
	}
	const fieldName = node.name as string;
	return {
		...node,
		options: {
			...opts,
			create: {
				...create,
				post: (actionCtx: ClientActionContext, data: Record<string, unknown>) =>
					actionCtx.client
						.post(`${ctx.basePath}/select-create/${fieldName}`, data)
						.then((r) => r as { value: string; label: string }),
			},
		},
	};
}
