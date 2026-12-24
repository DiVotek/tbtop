/** A decoded JSON object: string keys, values not yet checked. */
export type Bag = Record<string, unknown>;

/** Whether `value` is a JSON object: not null, not a list. */
export const isBag = (value: unknown): value is Bag =>
	value !== null && typeof value === "object" && !Array.isArray(value);

/** `value` when it is a JSON object, otherwise `{}`. */
export const bagOf = (value: unknown): Bag => (isBag(value) ? value : {});

/** Whether `value` is a JSON scalar other than null: a string, number or boolean. */
export const isScalar = (value: unknown): value is string | number | boolean =>
	["string", "number", "boolean"].includes(typeof value);

/** Whether a sent value counts as not given: undefined, null, `""` or `[]`. */
export const isBlank = (value: unknown): boolean =>
	value === undefined ||
	value === null ||
	value === "" ||
	(Array.isArray(value) && value.length === 0);
