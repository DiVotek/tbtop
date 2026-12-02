import { Datetime } from "./fields/temporal";
import { formatPhpDate } from "./phpDate";
import { fieldsByKey } from "./ruleWalker";

type Bag = Record<string, unknown>;

const INSTANT = /^\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}(:\d{2}(\.\d+)?)?\s*(Z|[+-]\d{2}:?\d{2})$/i;

/**
 * DatetimeInput::normalize(): the client submits a datetime as a UTC instant
 * (2026-12-01T08:00:00.000Z for 10:00 picked in Europe/Kyiv). Every submitted
 * datetime value becomes that instant's wall clock in the app timezone
 * (`Y-m-d H:i:s`) before validation and the handler see it. A naive value is
 * already app-local; anything else passes through for validation to judge.
 */
export function normalizeDatetimeInput(input: Bag, children: unknown[]): Bag {
	let out = input;
	for (const [key, field] of Object.entries(fieldsByKey(children))) {
		if (field instanceof Datetime && !field.isTranslatableField()) {
			out = mapAt(out, key.split(".")) as Bag;
		}
	}
	return out;
}

/** Rewrites the value at a rule key; `*` is every row of a repeater. */
function mapAt(data: unknown, segments: string[]): unknown {
	if (data === null || typeof data !== "object") {
		return data;
	}
	const [head = "", ...rest] = segments;
	const copy: Bag | unknown[] = Array.isArray(data) ? [...data] : { ...(data as Bag) };
	const target = copy as Bag;
	const keys = head === "*" ? Object.keys(target) : [head];
	for (const key of keys) {
		if (!Object.hasOwn(target, key)) {
			continue;
		}
		target[key] = rest.length === 0 ? toAppTime(target[key]) : mapAt(target[key], rest);
	}
	return copy;
}

function toAppTime(value: unknown): unknown {
	if (typeof value !== "string" || !INSTANT.test(value.trim())) {
		return value;
	}
	const instant = new Date(value.trim().replace(" ", "T"));
	if (Number.isNaN(instant.getTime())) {
		return value;
	}
	return formatPhpDate(instant, "Y-m-d H:i:s");
}
