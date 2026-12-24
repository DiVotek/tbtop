/** A decoded JSON object: string keys, values not yet checked. */
export type Bag = Record<string, unknown>;

/** Whether `value` is a JSON object: not null, not a list. */
export const isBag = (value: unknown): value is Bag =>
	value !== null && typeof value === "object" && !Array.isArray(value);

/** `value` when it is a JSON object, otherwise `{}`. */
export const bagOf = (value: unknown): Bag => (isBag(value) ? value : {});
