/**
 * A field endpoint (select-options, relation-search, uploads...) names its
 * field by its path below the enclosing repeaters ("rows.products"), so
 * same-named fields of two repeaters, or of two blocks, do not answer for each
 * other. No row index: every row shares the field's definition. A top-level
 * field keeps its bare name.
 */
import type { NodeMeta, StructureNode } from "../structure/types";

interface PathCtx {
	fieldPrefix?: string;
}

/** The node as its endpoints name it: its path below the enclosing repeaters. */
export function routed(node: StructureNode, meta: NodeMeta, ctx: PathCtx): StructureNode {
	if (!ctx.fieldPrefix || !node.name) {
		return { ...node, meta };
	}
	return { ...node, meta, name: `${ctx.fieldPrefix}${node.name}` };
}

/** A repeater's row fields walk under its name. */
export function rowCtx<C extends PathCtx>(node: StructureNode, ctx: C): C {
	if (node.kind !== "repeater" || !node.name) {
		return ctx;
	}
	return { ...ctx, fieldPrefix: `${ctx.fieldPrefix ?? ""}${node.name}.` };
}
