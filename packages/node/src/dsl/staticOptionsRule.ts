import { CheckboxList, Radio, Select, ToggleButtons } from "./fields/choices";
import type { Field } from "./fields/field";

const DEMANDS_VALUE = ["nullable", "required", "filled", "present", "accepted"];

/**
 * The `in` rule a fixed option list implies (StaticOptionsRule.php): a select,
 * radio, checkbox list or toggle buttons with static options() accepts only
 * those values, and so does an inline select column. A select with query() or
 * creatable(), a field with allowAnyValue(), and one with its own `in:` rule
 * get none.
 *
 * Disabled options stay accepted. `nullable` joins the rules when none of
 * nullable/required/filled/present/accepted is there, so an empty value stays
 * legal. A list value is checked per element under `key.*`.
 */
export function staticOptionsRuleForField(field: Field, entries: string[]): string[] {
	return apply(fieldValues(field), entries);
}

/** `entries` plus the rules an inline select column's options imply. */
export function staticOptionsRuleForOptions(
	options: Record<string, unknown>[],
	entries: string[],
): string[] {
	return apply(
		options.map((o) => o.value),
		entries,
	);
}

/** Whether the field's value is a list, each element checked under `key.*`. */
export function isListField(field: Field): boolean {
	return (
		field instanceof CheckboxList ||
		((field instanceof Select || field instanceof ToggleButtons) && field.isMultiple())
	);
}

function fieldValues(field: Field): unknown[] | null {
	const fixed =
		field instanceof Select ||
		field instanceof Radio ||
		field instanceof CheckboxList ||
		field instanceof ToggleButtons;
	if (!fixed || field.isAnyValueAllowed()) {
		return null;
	}
	if (field.optionValue("async") === true || field.optionValue("create") !== undefined) {
		return null;
	}
	const list = field.optionValue("options");
	return Array.isArray(list) ? list.map((o) => (o as { value?: unknown }).value) : null;
}

function apply(values: unknown[] | null, entries: string[]): string[] {
	if (values === null || values.length === 0 || hasRule(entries, ["in"])) {
		return entries;
	}
	const out = nullableUnlessDemanded(entries);
	const list = [...new Set(values.map(phpString))];
	return [...out, `in:${list.map((v) => `"${v.replaceAll('"', '""')}"`).join(",")}`];
}

/**
 * `entries` plus `nullable` unless one of nullable/required/filled/present/
 * accepted is there, so an empty value (null) stays legal. The rule walker
 * uses it for every list value too: the client submits null for a list it emptied.
 */
export function nullableUnlessDemanded(entries: string[]): string[] {
	return hasRule(entries, DEMANDS_VALUE) ? [...entries] : [...entries, "nullable"];
}

function hasRule(entries: string[], names: string[]): boolean {
	return entries.some((entry) => names.includes(entry.split(":", 1)[0] ?? entry));
}

/** PHP's `strval`: true is "1", false and null are "". */
function phpString(value: unknown): string {
	if (value === true) {
		return "1";
	}
	return value === false || value === null || value === undefined ? "" : String(value);
}
