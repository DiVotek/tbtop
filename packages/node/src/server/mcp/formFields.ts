import {
	collectRules,
	type Field,
	materialize,
	Relation,
	Richtext,
	type Rules,
	Select,
	type WireNode,
} from "../../dsl";
import { fieldsByKey } from "../../dsl/ruleWalker";
import { RICHTEXT_NODE_TYPES } from "./richtext";

/** Keys a remote reference may carry; any other key makes the value an ordinary one. */
const KEYS = ["url", "name", "alt"];

/** RemoteFiles::isRemote(): a `{url: "https://…"}` reference (media: plus `alt`, `name`). */
export function isRemote(value: unknown): value is { url: string; name?: string; alt?: string } {
	if (value === null || typeof value !== "object" || Array.isArray(value)) {
		return false;
	}
	const ref = value as Record<string, unknown>;
	return (
		typeof ref.url === "string" &&
		Object.entries(ref).every(([key, part]) => KEYS.includes(key) && typeof part === "string")
	);
}

/** Kinds whose value is a stored file, sent as `{url}` when the panel can fetch it. */
export const FILE_KINDS = ["upload", "media"];

/**
 * The file kinds that take `{url}` in this call: upload with mcp.fetchRemote,
 * media with a media library the user passes the gate of.
 */
export type FileKinds = readonly string[];

/** Whether a field of `kind` is excluded: a file field whose kind takes no `{url}` here. */
export const excludesKind = (kind: string, files: FileKinds) =>
	FILE_KINDS.includes(kind) && !files.includes(kind);

type Described = Record<string, unknown>;
type Named = { name: string; kind: string };

export interface FieldList {
	fields: Described[];
	excluded: (Named & { reason: string })[];
	/** Excluded fields a submit cannot do without. */
	required: Named[];
}

const present = (entries: Record<string, unknown>) =>
	Object.fromEntries(
		Object.entries(entries).filter(
			([, v]) => v !== undefined && v !== null && !(Array.isArray(v) && v.length === 0),
		),
	);

/** Whether query()'s options lookup serves the field: search() marks exactly these `dynamic`. */
export function isServed(field: Field): boolean {
	return (
		(field instanceof Select || field instanceof Relation) && field.queryClosure() !== undefined
	);
}

/** The field's choices as {value, label}, `dynamic` when query() serves them, null when free-form. */
export function optionsOf(field: Field, options: Record<string, unknown>): unknown {
	if (Array.isArray(options.options)) {
		return (options.options as Record<string, unknown>[]).map((option) => ({
			value: option.value ?? null,
			label: String(option.label ?? ""),
		}));
	}
	return isServed(field) ? "dynamic" : null;
}

/**
 * FormFields::describe(): `fields` keyed as fieldsByKey() keys them. A
 * container's children follow it as `name.*.child`; an excluded field counts
 * as required only when its row must exist.
 */
export async function describeFields(
	fields: Record<string, Field>,
	rules: Rules,
	files: FileKinds,
) {
	const out: FieldList = { fields: [], excluded: [], required: [] };
	const rowMandatory = new Map<string, boolean>();
	for (const [name, field] of Object.entries(fields)) {
		const cut = name.lastIndexOf(".*.");
		const mandatory = cut === -1 || rowMandatory.get(name.slice(0, cut)) === true;
		const node = await materialize<WireNode>(field.toNode());
		if (excludesKind(node.kind, files)) {
			exclude(out, { name, kind: node.kind }, mandatory && isRequired(name, rules));
			continue;
		}
		const minItems = Number(node.options.minItems ?? 0);
		rowMandatory.set(
			name,
			mandatory && ((rules[name] ?? []).includes("required") || minItems > 0),
		);
		const container = Object.keys(fields).some((key) => key.startsWith(`${name}.*.`));
		out.fields.push(await describeField(field, { name, node, rules, nested: !container }));
	}
	return out;
}

/** Lists an excluded field, and among the required ones when its absence blocks validation. */
function exclude(out: FieldList, field: Named, blocking: boolean): void {
	const reasons: Record<string, string> = {
		upload: "upload fields need the host's mcp.fetchRemote to be filled over MCP",
		media: "the media library is closed to this user (media gate, or no media library), so this field cannot be filled over MCP",
	};
	const reason = reasons[field.kind] ?? `${field.kind} fields cannot be filled over MCP`;
	out.excluded.push({ ...field, reason });
	out.required.push(...(blocking ? [field] : []));
}

/** `required` without `sometimes` on the same key (`name`, `name.*`, `name.en`); rule objects do not count. */
function isRequired(name: string, rules: Rules): boolean {
	return Object.entries(rules).some(
		([key, list]) =>
			(key === name || key.startsWith(`${name}.`)) &&
			list.includes("required") &&
			!list.includes("sometimes"),
	);
}

async function describeField(
	field: Field,
	at: { name: string; node: WireNode; rules: Rules; nested: boolean },
): Promise<Described> {
	const { name, node, rules } = at;
	const { options } = node;
	const nested = at.nested
		? Object.fromEntries(Object.entries(rules).filter(([key]) => key.startsWith(`${name}.`)))
		: {};
	return {
		...present({
			name,
			kind: node.kind,
			label: field.labelText(),
			help: options.helperText || undefined,
			rules: rules[name] ?? [],
			nestedRules: Object.keys(nested).length > 0 ? nested : undefined,
			mask: typeof options.mask === "string" ? options.mask : undefined,
			dependsOn: Array.isArray(options.dependsOn) ? options.dependsOn : undefined,
			options: optionsOf(field, options),
			...file(node.kind, options),
		}),
		...(field.isTranslatableField() ? { translatable: true } : {}),
		...(field instanceof Richtext ? await richtext(field) : {}),
	};
}

/** What a file field takes (FormFields::file()): `{url}`, within `accept`; nothing for other kinds. */
function file(kind: string, options: Record<string, unknown>): Described {
	if (!FILE_KINDS.includes(kind)) {
		return {};
	}
	const { accept } = options;
	return {
		value: "{url}",
		accept:
			typeof accept === "string"
				? accept.split(",").flatMap((part) => (part.trim() === "" ? [] : [part.trim()]))
				: accept,
		multiple: options.multiple === true ? true : undefined,
	};
}

/** The node types a document may hold, and each embed kind with the fields of its `data`. */
const EMBED_FILE = "a file inside a richtext embed cannot be sent as {url} over MCP";

async function richtext(field: Richtext): Promise<Described> {
	const embeds = await Promise.all(
		field.getEmbeds().map(async (embed) => {
			const children = embed.includedFields();
			// fetchInto() walks only the form's own fields: a file in an embed stays excluded.
			const described = await describeFields(
				fieldsByKey(children),
				collectRules(children),
				[],
			);
			return present({
				kind: embed.kind,
				label: embed.labelText(),
				fields: described.fields,
				excludedFields: described.excluded.map((entry) =>
					entry.kind === "upload" ? { ...entry, reason: EMBED_FILE } : entry,
				),
			});
		}),
	);
	return { nodes: RICHTEXT_NODE_TYPES, ...(embeds.length > 0 ? { embeds } : {}) };
}
