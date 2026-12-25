import { builtInKinds } from "../dsl/fieldKinds";
import type { Bag } from "./visit";
import * as wire from "./wire";

/**
 * A form's values as the client posts them: the page hands a stored upload
 * over as `{ path, url }`, and the client sends back only its path. Values a
 * test filled in are left as they are.
 */
export function postedValues(trees: unknown, form: string, data: Bag): Bag {
	const node = wire.named(trees, "form", form)[0]?.node;
	if (node === undefined) {
		return data;
	}
	const out = structuredClone(data);
	postScope(out, childNodes(node.options), new Set(builtInKinds()));
	return out;
}

/** Rewrites the values of one scope: the form, or one repeater row. */
function postScope(scope: Bag, children: wire.WireNode[], kinds: Set<string>): void {
	for (const child of children) {
		const name = child.name;
		if (child.kind === "form") {
			continue; // a form of its own, such as a modal's
		}
		if (name === undefined || !kinds.has(child.kind)) {
			postScope(scope, childNodes(child.options), kinds);
		} else if (name in scope) {
			scope[name] = postValue(child, scope[name], kinds);
		}
	}
}

function postValue(field: wire.WireNode, value: unknown, kinds: Set<string>): unknown {
	if (field.kind === "upload") {
		return uploadPaths(value, field.options?.translatable === true);
	}
	const nested = childNodes(field.options);
	for (const row of Array.isArray(value) ? value : [value]) {
		if (isBag(row)) {
			postScope(row, nested, kinds);
		}
	}
	return value;
}

function uploadPaths(value: unknown, translatable: boolean): unknown {
	if (Array.isArray(value)) {
		return value.map((item) => uploadPaths(item, false));
	}
	if (!isBag(value)) {
		return value;
	}
	if (typeof value.path === "string") {
		return value.path;
	}
	return translatable
		? Object.fromEntries(Object.entries(value).map(([k, v]) => [k, uploadPaths(v, false)]))
		: value;
}

/** The nodes right under a node's options, through any list or object that holds them. */
function childNodes(options: unknown): wire.WireNode[] {
	if (options === null || typeof options !== "object") {
		return [];
	}
	if (isNode(options)) {
		return [options];
	}
	return Object.values(options).flatMap(childNodes);
}

const isBag = (value: unknown): value is Bag =>
	value !== null && typeof value === "object" && !Array.isArray(value);

const isNode = (value: object): value is wire.WireNode =>
	typeof (value as wire.WireNode).kind === "string" && ("options" in value || "meta" in value);
