/**
 * One parent's value as a dependent's closures see it: a scalar as a string,
 * a multi-value parent (multiple select, checkbox list, tags) as a list of
 * strings, a daterange as a map of strings ({from, to}).
 */
export type DepValue = string | string[] | Record<string, string>;
export type Deps = Record<string, DepValue>;

/**
 * Declared keys only, scalars as strings, booleans "1"/"0", empty values
 * dropped: the dep shape every record-seeded closure sees (DependencyFilter.php).
 */
export function dependencyValues(declared: string[], bag: Record<string, unknown>): Deps {
	const out: Deps = {};
	for (const field of declared) {
		const value = depValue(resolve(bag, field), (v) => scalarText(v) ?? "");
		if (isPresent(value)) {
			out[field] = value;
		}
	}
	return out;
}

/** A list keeps its non-empty scalars, a map its non-empty scalar entries. */
export function depValue(value: unknown, text: (scalar: unknown) => string): DepValue {
	if (Array.isArray(value)) {
		return value.map(text).filter((v) => v !== "");
	}
	if (value !== null && typeof value === "object") {
		return Object.fromEntries(
			Object.entries(value as Record<string, unknown>)
				.map(([key, v]) => [key, text(v)] as const)
				.filter(([, v]) => v !== ""),
		);
	}
	return text(value);
}

export function isPresent(value: DepValue): boolean {
	if (typeof value === "string") {
		return value !== "";
	}
	return Array.isArray(value) ? value.length > 0 : Object.keys(value).length > 0;
}

function scalarText(value: unknown): string | null {
	if (typeof value === "boolean") {
		return value ? "1" : "0";
	}
	if (typeof value === "string" || typeof value === "number") {
		return String(value);
	}
	return null;
}

function resolve(bag: Record<string, unknown>, field: string): unknown {
	if (Object.hasOwn(bag, field)) {
		return bag[field];
	}
	const dot = field.indexOf(".");
	if (dot <= 0) {
		return null;
	}
	const parent = bag[field.slice(0, dot)];
	return parent !== null && typeof parent === "object"
		? (parent as Record<string, unknown>)[field.slice(dot + 1)]
		: null;
}
