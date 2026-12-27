import { currentContext, defaultLocale } from "./context";
import { Select } from "./fields/choices";
import { Field } from "./fields/field";
import { Upload } from "./fields/files";
import { NumberField } from "./fields/numbers";
import { DateField, Daterange } from "./fields/temporal";
import { isConditionMet } from "./inclusion";
import { Node } from "./node";
import { numericRule } from "./numericRule";
import {
	isListField,
	nullableUnlessDemanded,
	staticOptionsRuleForField,
} from "./staticOptionsRule";
import { descendants } from "./walk";

export type Rules = Record<string, string[]>;

/**
 * Whole-field rules: on `field.*` the implicit family never runs for `[]`.
 * `distinct` is not one: it compares sibling `field.*` values.
 */
const FIELD_LEVEL = ["nullable", "array", "min", "max", "size", "between", "present", "filled"];
const FIELD_LEVEL_PREFIXES = ["required", "missing", "prohibited"];

/**
 * Validation rules a form's fields declare (RuleWalker.php): repeater rows as
 * `parent.*.child`, translatable fields as `field.locale`.
 */
export function collectRules(children: unknown[], prefix = ""): Rules {
	const rules: Rules = {};
	for (const [key, field] of Object.entries(fieldsByKey(children, prefix))) {
		Object.assign(rules, fromField(field, key.slice(0, key.length - field.name.length)));
	}
	return rules;
}

/**
 * `key → label` for every labelled field, keyed as collectRules() keys it
 * (RuleWalker::collectAttributes): translatable fields per locale, multiple
 * selects and uploads also under `key.*`, repeater rows under `key.*.child`.
 */
export function collectAttributes(children: unknown[], prefix = ""): Record<string, string> {
	const attributes: Record<string, string> = {};
	for (const field of submittedFields(children)) {
		Object.assign(attributes, attributesOf(field, `${prefix}${field.name}`));
	}
	return attributes;
}

function attributesOf(field: Field, key: string): Record<string, string> {
	const label = field.labelText();
	const locales = field.isTranslatableField() ? currentContext().contentLocales : null;
	const own: Record<string, string> =
		label === null
			? {}
			: Object.fromEntries(
					locales === null
						? [[key, label]]
						: // The locale map's own key too: "must be an array" names the field.
							[
								[key, label],
								...locales.map((locale) => [
									`${key}.${locale}`,
									`${label} (${locale})`,
								]),
							],
				);
	const multiple = isListField(field) || (field instanceof Upload && field.isMultiple());
	const elements = multiple
		? Object.fromEntries(Object.entries(own).map(([k, v]) => [`${k}.*`, v]))
		: {};
	const rows = field.childFields();
	const nested = rows.length > 0 ? collectAttributes(rows, `${key}.*.`) : {};
	// PHP's `+=`: the field's own keys win over its rows'.
	return { ...nested, ...elements, ...own };
}

/** Every field the walk reads, keyed by its own rule key. */
export function fieldsByKey(children: unknown[], prefix = ""): Record<string, Field> {
	const out: Record<string, Field> = {};
	for (const field of submittedFields(children)) {
		const key = `${prefix}${field.name}`;
		out[key] = field;
		if (!field.isTranslatableField()) {
			Object.assign(out, fieldsByKey(field.childFields(), `${key}.*.`));
		}
	}
	return out;
}

/** RuleWalker::valueKeys(): the keys a field's value is stored under, one per content locale when translatable. */
export function valueKeys(field: Field, key: string): string[] {
	return field.isTranslatableField()
		? currentContext().contentLocales.map((locale) => `${key}.${locale}`)
		: [key];
}

/** The fields a form submits, in order: layout walked through, containers as one entry. */
export function submittedFields(children: unknown[]): Field[] {
	const fields: Field[] = [];
	for (const child of children) {
		if (!isConditionMet(child)) {
			continue;
		}
		if (child instanceof Field) {
			fields.push(child);
		} else if (child instanceof Node) {
			fields.push(...submittedFields(descendants(child)));
		}
	}
	return fields;
}

function fromField(field: Field, prefix: string): Rules {
	const key = `${prefix}${field.name}`;
	if (field.isTranslatableField()) {
		return translatableRules(field, key);
	}
	if (field instanceof Upload) {
		return uploadRules(field, key, field.ruleEntries());
	}
	const own =
		field instanceof NumberField ? numericRule(field.ruleEntries()) : field.ruleEntries();
	const entries = staticOptionsRuleForField(field, own);
	// A checkbox list / toggle buttons splits only when its options imply `in`:
	// its declared rules otherwise keep applying to the whole value.
	if (isListField(field) && (field instanceof Select || entries !== own)) {
		return splitRules(key, entries, []);
	}
	// Rule-less fields get a permissive baseline so they stay in the validated payload.
	return { [key]: temporalRules(field, entries.length === 0 ? ["nullable"] : entries) };
}

/**
 * A date's minDate()/maxDate() and a daterange's order, checked on the server
 * too: the picker enforces them, a crafted request does not (RuleWalker.php).
 */
function temporalRules(field: Field, entries: string[]): string[] {
	if (field instanceof Daterange) {
		return [...entries, "daterange_order"];
	}
	if (!(field instanceof DateField)) {
		return entries;
	}
	const min = field.optionValue("minDate");
	const max = field.optionValue("maxDate");
	const bounds = [
		...(typeof min === "string" ? [`after_or_equal:${min}`] : []),
		...(typeof max === "string" ? [`before_or_equal:${max}`] : []),
	];
	return bounds.length === 0 ? entries : [...nullableUnlessDemanded(entries), ...bounds];
}

function translatableRules(field: Field, key: string): Rules {
	const { contentLocales } = currentContext();
	const fallback = defaultLocale();
	const overrides = field.localeRuleEntries();
	const rules: Rules = { [key]: ["nullable", "array"] };
	for (const locale of contentLocales) {
		const own = locale === fallback ? field.ruleEntries() : [];
		const entries = overrides[locale] ?? (own.length > 0 ? own : ["nullable"]);
		Object.assign(
			rules,
			field instanceof Upload
				? uploadRules(field, `${key}.${locale}`, entries)
				: { [`${key}.${locale}`]: entries },
		);
	}
	return rules;
}

/** Upload values are stored path strings; a multiple upload validates each under `key.*`. */
function uploadRules(field: Upload, key: string, entries: string[]): Rules {
	if (!field.isMultiple()) {
		if (entries.length === 0) {
			return { [key]: ["nullable", "string"] };
		}
		return { [key]: entries.includes("string") ? entries : [...entries, "string"] };
	}
	const maxFiles = field.optionValue("maxFiles");
	const hasMax = entries.some((entry) => ruleName(entry) === "max");
	const implied = !hasMax && typeof maxFiles === "number" ? [`max:${maxFiles}`] : [];
	const rules = splitRules(key, [...entries, ...implied], ["string"]);
	return { [key]: rules[key] ?? [], [`${key}.*`]: rules[`${key}.*`] ?? ["string"] };
}

/** Field-level rules on `key` (after `array`), the rest on each element under `key.*`. */
function splitRules(key: string, entries: string[], element: string[]): Rules {
	const fieldRules = ["array"];
	const elementRules = [...element];
	for (const entry of entries) {
		if (!isFieldLevel(ruleName(entry))) {
			elementRules.push(entry);
		} else if (entry !== "array") {
			fieldRules.push(entry);
		}
	}
	const listRules = nullableUnlessDemanded(fieldRules);
	return elementRules.length > 0
		? { [key]: listRules, [`${key}.*`]: elementRules }
		: { [key]: listRules };
}

function ruleName(entry: string): string {
	return entry.split(":", 1)[0] ?? entry;
}

function isFieldLevel(name: string): boolean {
	return FIELD_LEVEL.includes(name) || FIELD_LEVEL_PREFIXES.some((p) => name.startsWith(p));
}
