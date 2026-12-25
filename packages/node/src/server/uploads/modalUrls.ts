import { FormBuilder, modalData as normalizedModalData } from "../../dsl";
import { actionSearchDescendants, resolveActionNode } from "../../dsl/walk";
import type { EndpointCtx } from "../endpoints/types";
import { withUploadUrls } from "./urls";

/**
 * A modal's query data as it ships: dates normalized (dsl modalData) and stored
 * uploads as `{path, url}`, as a page form's are.
 */
export function modalData(raw: unknown, action: unknown, ctx: EndpointCtx): Promise<unknown> {
	const data = normalizedModalData(raw, action);
	const node = resolveActionNode(action);
	if (node === null || data === null || typeof data !== "object" || Array.isArray(data)) {
		return Promise.resolve(data);
	}
	// A modal's form is a builder, not a Node: read its fields through it.
	const children = actionSearchDescendants(node).flatMap((child) =>
		child instanceof FormBuilder ? child.includedChildren() : [child],
	);
	const pagePath = new URL(ctx.request.url).pathname.replace(/\/actions\/[^/]+\/data\/?$/, "");
	return withUploadUrls(data as Record<string, unknown>, children, {
		options: ctx.options,
		pagePath,
	});
}
