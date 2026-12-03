export interface Resolved {
	path: string[];
	value: unknown;
	/** The repeater row each `*` segment landed on, outermost first. */
	rows: unknown[];
}

/**
 * Resolves a dotted key against the data. A `*` segment fans out over every
 * element of an array at that point (`items.*.name` → `items.0.name`,
 * `items.1.name`), mirroring how Laravel expands wildcard rules; a non-array
 * under `*` yields nothing, so an empty repeater raises no sub-field issues.
 * Concrete segments keep resolving past a missing value so a required leaf
 * is still reported as undefined.
 */
export function resolvePaths(input: unknown, segments: string[]): Resolved[] {
	return resolveFrom(input, segments, { path: [], value: input, rows: [] });
}

/** `at` is the walk so far: the path resolved and the rows passed through. */
function resolveFrom(input: unknown, segments: string[], at: Resolved): Resolved[] {
	const [head, ...rest] = segments;
	if (head === undefined) {
		return [{ ...at, value: input }];
	}
	if (head !== "*") {
		return resolveFrom(memberOf(input, head), rest, { ...at, path: [...at.path, head] });
	}
	if (!Array.isArray(input)) {
		return [];
	}
	return input.flatMap((item, index) =>
		resolveFrom(item, rest, {
			...at,
			path: [...at.path, String(index)],
			rows: [...at.rows, item],
		}),
	);
}

function memberOf(value: unknown, key: string): unknown {
	if (value === null || typeof value !== "object") {
		return undefined;
	}
	return (value as Record<string, unknown>)[key];
}
