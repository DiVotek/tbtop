import { currentContext, defaultLocale } from "./context";
import { Field } from "./fields/field";
import { Repeater } from "./fields/nested";
import { Password } from "./fields/strings";
import { DateField } from "./fields/temporal";
import { isConditionMet } from "./inclusion";
import { Node } from "./node";
import { formatPhpDate } from "./phpDate";
import { actionSearchDescendants, collectAll, descendants, resolveActionNode } from "./walk";

type Record_ = Record<string, unknown>;

/**
 * A form's record as it ships in page props: field defaults seeded into
 * absent keys, date instants cut to their day, translatable scalars expanded
 * to locale maps (RecordDefaults, DateRecord, TranslatableRecord).
 */
export function recordData(record: Record_, children: unknown[]): Record_ {
	return stripSecrets(
		normalizeTranslatable(normalizeDates(seedDefaults(record, children), children), children),
		children,
	);
}

/** SecretRecord::seed(): each secret() password learns what the raw record holds for it. */
export function seedSecrets(record: Record_, children: unknown[]): void {
	assertTopLevelSecrets(children);
	const seeded = seedDefaults(record, children);
	for (const field of secretFields(children)) {
		field.seedStored(seeded[field.name] ?? null);
	}
}

/** SecretRecord::strip(): a secret() password's stored value never ships. */
function stripSecrets(record: Record_, children: unknown[]): Record_ {
	const out = { ...record };
	for (const field of secretFields(children)) {
		delete out[field.name];
	}
	return out;
}

/**
 * SecretRecord::applyInput(): a secret() password's `null` (or `""`, which counts
 * as null even without emptyToNull) is dropped unless the field is clearable(),
 * so the key is absent as for a field left alone.
 */
export function applySecretInput(input: Record_, children: unknown[]): Record_ {
	const out = { ...input };
	for (const field of secretFields(children)) {
		if (!Object.hasOwn(out, field.name)) {
			continue;
		}
		if (out[field.name] === "") {
			out[field.name] = null;
		}
		if (out[field.name] === null && !field.isClearable()) {
			delete out[field.name];
		}
	}
	return out;
}

/**
 * SecretRecord::assertNoQueryModalSecret(): a query() modal's form is filled from
 * whatever the query returns, never seeded or stripped, so a secret() there would
 * ship its value: refuse it.
 */
export function assertNoQueryModalSecret(body: unknown, action: string): void {
	const fields = (body as { getFields?: () => unknown[] } | null)?.getFields?.() ?? [];
	const found = collectAll(fields, (c) => c instanceof Password && c.isSecret())[0] as
		| Password
		| undefined;
	if (found !== undefined) {
		throw new Error(
			`password "${found.name}": secret() does not work in a modal form loaded by query() (action "${action}").`,
		);
	}
}

/** A secret() inside a repeater row is neither seeded nor stripped: refuse it instead of leaking. */
function assertTopLevelSecrets(children: unknown[]): void {
	const top = new Set<unknown>(secretFields(children));
	const all = collectAll(children, (c) => c instanceof Password && c.isSecret()) as Password[];
	const nested = all.find((field) => !top.has(field));
	if (nested !== undefined) {
		throw new Error(
			`password "${nested.name}": secret() works on a top-level form field only, not inside a repeater.`,
		);
	}
}

function secretFields(children: unknown[]): Password[] {
	return topLevelFields(children).filter(
		(f): f is Password => f instanceof Password && f.isSecret(),
	);
}

/** Absent keys only: record({x: null}) keeps the null. */
export function seedDefaults(record: Record_, children: unknown[]): Record_ {
	const out = { ...record };
	for (const field of topLevelFields(children)) {
		if (Object.hasOwn(out, field.name)) {
			continue;
		}
		const seed = field instanceof Repeater ? repeaterRows(field) : field.defaultValue();
		if (seed !== null && seed !== undefined) {
			out[field.name] = seed;
		}
	}
	return out;
}

/** Layout containers are transparent; repeater rows are their own level. */
export function topLevelFields(children: unknown[]): Field[] {
	const out: Field[] = [];
	for (const child of children) {
		if (!isConditionMet(child)) {
			continue;
		}
		if (child instanceof Field) {
			out.push(child);
		}
		if (!(child instanceof Repeater)) {
			out.push(...topLevelFields(descendants(child)));
		}
	}
	return out;
}

function repeaterRows(field: Repeater): unknown[] | null {
	const fallback = field.defaultValue();
	const rows = Array.isArray(fallback) ? [...fallback] : [];
	const wanted = field.defaultItemCount();
	if (rows.length === 0 && wanted === 0) {
		return null;
	}
	while (rows.length < wanted) {
		rows.push({});
	}
	return rows;
}

/** A modal query()'s data: date fields in the modal body get a day, as recordData() gives a page form. */
export function modalData(data: unknown, action: unknown): unknown {
	const node = resolveActionNode(action);
	if (node === null || data === null || typeof data !== "object" || Array.isArray(data)) {
		return data;
	}
	return normalizeDates(data as Record_, actionSearchDescendants(node));
}

const INSTANT = /^\d{4}-\d{2}-\d{2}[T ]/;

/** A date field's value is a Y-m-d day, read in the app timezone. */
function normalizeDates(record: Record_, children: unknown[]): Record_ {
	const out = { ...record };
	for (const name of namesOf(children, (c) => c instanceof DateField)) {
		const value = out[name];
		if (value instanceof Date || (typeof value === "string" && INSTANT.test(value))) {
			out[name] = formatPhpDate(value, "Y-m-d");
		}
	}
	return out;
}

/** Translatable record values are locale maps; a legacy scalar lands in the default locale. */
function normalizeTranslatable(record: Record_, children: unknown[]): Record_ {
	const out = { ...record };
	const isTranslatable = (c: unknown) => c instanceof Field && c.isTranslatableField();
	for (const name of namesOf(children, isTranslatable)) {
		const value = out[name];
		if (Object.hasOwn(out, name) && value !== null && typeof value !== "object") {
			out[name] = toLocaleMap(value);
		}
	}
	return out;
}

/** Node containers only: a repeater's sub-fields never live at the top level. */
function namesOf(children: unknown[], matches: (child: unknown) => boolean): string[] {
	const names: string[] = [];
	for (const child of children) {
		if (!isConditionMet(child)) {
			continue;
		}
		if (matches(child)) {
			names.push((child as Field).name);
		} else if (child instanceof Node) {
			names.push(...namesOf(descendants(child), matches));
		}
	}
	return names;
}

function toLocaleMap(value: unknown): Record_ {
	const context = currentContext();
	const map: Record_ = Object.fromEntries(context.contentLocales.map((l) => [l, null]));
	map[defaultLocale(context)] = value;
	return map;
}
