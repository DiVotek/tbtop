/** A plain key/value object: not null and not an array. */
export function isBag(value: unknown): value is Record<string, unknown> {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}
