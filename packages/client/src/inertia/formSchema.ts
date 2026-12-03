import type { ConditionContext, FormSchema, HiddenFieldError } from "../structure/types";
import type { FormFieldEntry, HiddenCheck } from "./collectConstraints";
import { checkField } from "./constraints";
import { type Resolved, resolvePaths } from "./resolvePaths";

type Bag = Record<string, unknown>;

interface Issue {
	path: string[];
	message: string;
}

/**
 * The form's client validator: compileConstraints' checks, minus every field
 * a hiddenIf (its own or an enclosing node's) hides at the values being
 * checked — the user cannot see or fix it, the way Laravel's exclude_if
 * skips it. Also tells which field errors sit on such hidden fields, so a
 * failed submit can name them instead of failing silently.
 */
export function compileFormSchema(fields: Record<string, FormFieldEntry>): FormSchema {
	return {
		parse(input: unknown): unknown {
			const issues = Object.entries(fields).flatMap(([key, entry]) =>
				issuesFor(input, key, entry),
			);
			if (issues.length > 0) {
				throw { issues };
			}
			return input;
		},
		hiddenErrors(input: unknown, errors: Record<string, string>): HiddenFieldError[] {
			return Object.entries(fields).flatMap(([key, entry]) =>
				hiddenErrorsFor({ input, errors }, key, entry),
			);
		},
	};
}

function issuesFor(input: unknown, key: string, entry: FormFieldEntry): Issue[] {
	const rules = entry.constraints;
	if (!rules) {
		return [];
	}
	const issues: Issue[] = [];
	for (const at of resolvePaths(input, key.split("."))) {
		if (isHiddenAt(entry.hiddenWhen, input, at)) {
			continue;
		}
		const value = rules.normalizeValue ? rules.normalizeValue(at.value) : at.value;
		const message = checkField(value, rules);
		if (message) {
			issues.push({ path: at.path, message });
		}
	}
	return issues;
}

interface Submitted {
	input: unknown;
	errors: Record<string, string>;
}

function hiddenErrorsFor(
	{ input, errors }: Submitted,
	key: string,
	entry: FormFieldEntry,
): HiddenFieldError[] {
	const out: HiddenFieldError[] = [];
	for (const at of resolvePaths(input, key.split("."))) {
		const name = at.path.join(".");
		const message = errors[name];
		if (message !== undefined && isHiddenAt(entry.hiddenWhen, input, at)) {
			out.push({ name, label: entry.label ?? name, message });
		}
	}
	return out;
}

function isHiddenAt(checks: HiddenCheck[], input: unknown, at: Resolved): boolean {
	return checks.some((check) => check.isHidden(conditionContext(check.depth, input, at.rows)));
}

/** Row-scoped like the renderer: data is the row, `$root.` the form. */
function conditionContext(depth: number, input: unknown, rows: unknown[]): ConditionContext {
	const root = asBag(input);
	if (depth === 0) {
		return { record: undefined, data: root, user: null };
	}
	return { record: undefined, data: asBag(rows[depth - 1]), user: null, root };
}

function asBag(value: unknown): Bag {
	return value !== null && typeof value === "object" && !Array.isArray(value)
		? (value as Bag)
		: {};
}
