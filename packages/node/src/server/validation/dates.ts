import { currentContext } from "../../dsl/context";
import { type Moment, parseMoment } from "../../dsl/dateParse";
import type { RuleInput } from "./checks";
import { dataGet } from "./data";

/** Laravel's after / before / after_or_equal / before_or_equal / date_equals. */
const COMPARE: Record<string, (value: number, other: number) => boolean> = {
	after: (v, o) => v > o,
	after_or_equal: (v, o) => v >= o,
	before: (v, o) => v < o,
	before_or_equal: (v, o) => v <= o,
	date_equals: (v, o) => v === o,
};

export const DATE_RULES = Object.keys(COMPARE);

/**
 * Laravel's compareDates: the parameter is a date expression first, else the
 * key of another field. An empty other field compares as PHP compares an int
 * with null: after and after_or_equal pass, the rest fail.
 */
export function dateRule(name: string): (input: RuleInput) => boolean {
	return ({ value, params, data }) => {
		const own = epoch(value);
		const param = params[0];
		if (own === null || param === undefined) {
			return false;
		}
		const other = expression(param) ?? epoch(dataGet(data, param));
		if (other === null) {
			return name === "after" || name === "after_or_equal";
		}
		return COMPARE[name]?.(own, other) ?? false;
	};
}

/** True when the parameter reads as a date, not as another field's key. */
export function isDateExpression(param: string): boolean {
	return expression(param) !== null;
}

/**
 * A daterange's end may not come before its start (DaterangeOrder.php); an
 * open end passes. Failing, it reads as after_or_equal of the start.
 */
export function daterangeOrder({ value }: RuleInput): boolean {
	if (value === null || typeof value !== "object" || Array.isArray(value)) {
		return true;
	}
	const { from, to } = value as Record<string, unknown>;
	const start = typeof from === "string" && from !== "" ? epoch(from) : null;
	const end = typeof to === "string" && to !== "" ? epoch(to) : null;
	return start === null || end === null || end >= start;
}

function epoch(value: unknown): number | null {
	if (typeof value !== "string" || value.trim() === "") {
		return null;
	}
	return expression(value);
}

/** A date, a datetime or one of strtotime's words, read in the app timezone. */
function expression(text: string): number | null {
	const zone = currentContext().timezone;
	const word = text.trim().toLowerCase();
	const now = new Date();
	if (word === "now") {
		return now.getTime();
	}
	const shift = { today: 0, midnight: 0, tomorrow: 1, yesterday: -1 }[word];
	if (shift !== undefined) {
		const today = parseMoment(now, zone);
		return today === null
			? null
			: instant({ ...today, hour: 0, minute: 0, second: 0, micro: 0 }) + shift * 86_400_000;
	}
	if (!/^\d{4}-\d{2}-\d{2}/.test(text.trim())) {
		return null;
	}
	const moment = parseMoment(text, zone);
	return moment === null ? null : instant(moment);
}

function instant(m: Moment): number {
	return (
		Date.UTC(
			m.year,
			m.month - 1,
			m.day,
			m.hour,
			m.minute,
			m.second,
			Math.floor(m.micro / 1000),
		) -
		m.offset * 60_000
	);
}
