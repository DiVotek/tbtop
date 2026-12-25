import { isBag } from "../lib/isBag";
import type { AutosaveSpec } from "../structure/formAutosave";
import { structureChildren } from "../structure/structureChildren";
import type { StructureNode } from "../structure/types";
import type { BoundAutosave } from "../structure/useFormAutosave";
import { serializeFormData } from "./serializeFormData";

type Bag = Record<string, unknown>;

/**
 * The form's `autosave` option bound to its page: the action endpoint, the
 * form's submit serialization, and which answer keys it may write back —
 * only values no node of the form renders (a lock version in the record), so
 * an autosave answer can never overwrite what the user is typing.
 */
export function bindAutosave(form: StructureNode, basePath: string): BoundAutosave | undefined {
	const spec = readAutosaveSpec((form.options as Bag | undefined)?.autosave);
	if (!spec) {
		return undefined;
	}
	const rendered = new Set(namesIn(structureChildren(form.options as Bag)));
	return {
		...spec,
		endpoint: `${basePath}/actions/${spec.action}`,
		serialize: (data) => serializeFormData(data, form),
		writable: (key) => !rendered.has(key),
	};
}

function namesIn(nodes: StructureNode[]): string[] {
	// Every name counts, a named container's children too: a key wrongly
	// counted as rendered only costs a write-back, a missed one could overwrite
	// what the user types.
	return nodes.flatMap((node) => [
		...(node.name ? [node.name] : []),
		...namesIn(structureChildren(node.options as Bag)),
	]);
}

/** Reads the wire option; null when absent or malformed. */
export function readAutosaveSpec(raw: unknown): AutosaveSpec | null {
	if (!isBag(raw) || typeof raw.action !== "string" || raw.action === "") {
		return null;
	}
	const idle = positive(raw.idle, 10);
	return { action: raw.action, idle, max: Math.max(positive(raw.max, 60), idle) };
}

function positive(value: unknown, fallback: number): number {
	return typeof value === "number" && Number.isFinite(value) && value > 0 ? value : fallback;
}
