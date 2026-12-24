import { serializeRichtext } from "../fields/richtext/textPreview";
import { getBlockDescriptor } from "../render/blockRegistry";
import { structureChildren } from "../structure/structureChildren";
import type { ConditionFn, StructureNode } from "../structure/types";
import { type ConditionAst, compileCondition } from "./conditionCompiler";
import type { FieldConstraints } from "./constraints";

type Bag = Record<string, unknown>;

/**
 * One hiddenIf on the way to a field: its own or an enclosing node's. `depth`
 * is how many repeater rows deep it sits — 0 evaluates against the form's
 * values, n against the n-th row the field's key fans out over, the same
 * scope the renderer hides it in.
 */
export interface HiddenCheck {
	depth: number;
	isHidden: ConditionFn;
}

export interface FormFieldEntry {
	constraints?: FieldConstraints;
	label?: string;
	hiddenWhen: HiddenCheck[];
}

interface Scope {
	defaultLocale: string;
	/** `items.*.` while inside a repeater's rows, "" at the form root. */
	prefix: string;
	depth: number;
	hidden: HiddenCheck[];
}

/**
 * Walks a form's structure collecting every field into a flat map keyed the
 * way the server's RuleWalker keys its rules, so client and server flag the
 * same paths: a translatable field is `name.{defaultLocale}`, a repeater
 * sub-field is `items.*.name` (the `*` is expanded per row at parse time).
 * Sub-fields of a translatable repeater are skipped — its value is a locale
 * map of rows and the server collects no rules for them either. The create
 * mini-form of a select is a separate form and stays out. Each entry carries
 * the hiddenIf chain above the field, so a field the user cannot see is not
 * checked (formSchema.ts).
 */
export function collectFormFields(
	node: StructureNode,
	defaultLocale = "en",
): Record<string, FormFieldEntry> {
	const acc: Record<string, FormFieldEntry> = {};
	collectInto(node, acc, { defaultLocale, prefix: "", depth: 0, hidden: [] });
	return acc;
}

/** The wire constraints alone, keyed like collectFormFields(). */
export function collectConstraints(
	node: StructureNode,
	defaultLocale = "en",
): Record<string, FieldConstraints> {
	const out: Record<string, FieldConstraints> = {};
	for (const [key, entry] of Object.entries(collectFormFields(node, defaultLocale))) {
		if (entry.constraints) {
			out[key] = entry.constraints;
		}
	}
	return out;
}

function collectInto(node: StructureNode, acc: Record<string, FormFieldEntry>, outer: Scope): void {
	const opts = (node.options ?? {}) as Bag;
	const scope = withOwnHidden(node, outer);
	if (!isNamedField(node)) {
		collectChildren(opts, acc, scope);
		return;
	}
	const isTranslatable = opts.translatable === true;
	acc[fieldKey(node.name, isTranslatable, scope)] = {
		...fieldConstraints(node.kind, opts),
		...(typeof opts.label === "string" ? { label: opts.label } : {}),
		hiddenWhen: scope.hidden,
	};
	if (isTranslatable) {
		return;
	}
	collectChildren(opts, acc, {
		...scope,
		prefix: `${scope.prefix}${node.name}.*.`,
		depth: scope.depth + 1,
	});
}

/** A static hidden never renders; a hiddenIf (wire AST or already compiled) hides while it holds. */
function withOwnHidden(node: StructureNode, scope: Scope): Scope {
	const meta = (node.meta ?? {}) as Bag;
	const isHidden = hiddenCondition(meta);
	return isHidden
		? { ...scope, hidden: [...scope.hidden, { depth: scope.depth, isHidden }] }
		: scope;
}

function hiddenCondition(meta: Bag): ConditionFn | null {
	if (meta.hidden === true) {
		return () => true;
	}
	const hiddenIf = meta.hiddenIf ?? meta.hidden;
	if (typeof hiddenIf === "function") {
		return hiddenIf as ConditionFn;
	}
	if (hiddenIf !== null && typeof hiddenIf === "object") {
		return compileCondition(hiddenIf as ConditionAst);
	}
	return null;
}

/**
 * A stored secret() password is left out of the submit until replaced, so its
 * `required` holds server-side (`sometimes`) — the client must not flag it either.
 */
/**
 * A number field is always checked as numeric: what it cannot read as a
 * number it sends as the typed text, which the server's `numeric` refuses too.
 */
function fieldConstraints(kind: string, opts: Bag): { constraints?: FieldConstraints } {
	const own = opts.constraints ? ownConstraints(kind, opts) : undefined;
	if (kind === "number") {
		return { constraints: { ...own, numeric: true } };
	}
	return own ? { constraints: own } : {};
}

function ownConstraints(kind: string, opts: Bag): FieldConstraints {
	const constraints = opts.constraints as FieldConstraints;
	if (kind === "richtext") {
		return { ...constraints, normalizeValue: serializeRichtext };
	}
	const secret = opts.secret as { filled?: unknown } | undefined;
	if (secret?.filled !== true || !constraints.required) {
		return constraints;
	}
	const { required: _required, ...rest } = constraints;
	return rest;
}

function collectChildren(opts: Bag, acc: Record<string, FormFieldEntry>, scope: Scope): void {
	for (const child of structureChildren(opts)) {
		collectInto(child, acc, scope);
	}
}

function fieldKey(name: string, isTranslatable: boolean, scope: Scope): string {
	const key = `${scope.prefix}${name}`;
	return isTranslatable ? `${key}.${scope.defaultLocale}` : key;
}

/** Field vs layout comes from the registry: a named tabs node (URL state) is not a field. */
function isNamedField(node: StructureNode): node is StructureNode & { name: string } {
	return getBlockDescriptor(node.kind)?.behavior === "field" && node.name !== undefined;
}
