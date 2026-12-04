import { CheckboxList, Radio, Select, ToggleButtons } from "./fields/choices";
import type { Field } from "./fields/field";

/**
 * The `in` rule a fixed option list implies (StaticOptionsRule.php): a select,
 * radio, checkbox list or toggle buttons with static options() accepts only
 * those values, and so does an inline select column. A select whose options
 * come from query() or that is creatable() gets none.
 *
 * Disabled options stay accepted. The rule never rejects an empty value: when
 * the field is neither nullable nor required, "" joins the list (Laravel
 * compares `(string) null`). A list value is checked per element under
 * `key.*`. A field that declares its own `in:` rule keeps it alone.
 */
export function staticOptionsRuleForField(field: Field, entries: string[]): string | null {
	return rule(fieldValues(field), entries, !isListField(field));
}

/** The rule for an inline-editable select column's static options. */
export function staticOptionsRuleForOptions(
	options: Record<string, unknown>[],
	entries: string[],
): string | null {
	return rule(
		options.map((o) => o.value),
		entries,
		true,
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
	if (
		!fixed ||
		field.optionValue("async") === true ||
		field.optionValue("create") !== undefined
	) {
		return null;
	}
	const list = field.optionValue("options");
	return Array.isArray(list) ? list.map((o) => (o as { value?: unknown }).value) : null;
}

/** blank: whether a null value may reach the rule — never for a list element. */
function rule(values: unknown[] | null, entries: string[], blank: boolean): string | null {
	if (values === null || values.length === 0 || entries.some((e) => e.startsWith("in:"))) {
		return null;
	}
	const list = values.map((v) => String(v ?? ""));
	if (blank && !list.includes("") && !rejectsNull(entries)) {
		list.push("");
	}
	return `in:${[...new Set(list)].map((v) => `"${v.replaceAll('"', '""')}"`).join(",")}`;
}

/** `nullable` skips a null; `required` fails first and ends the key's run. */
function rejectsNull(entries: string[]): boolean {
	return entries.includes("nullable") || entries.includes("required");
}
