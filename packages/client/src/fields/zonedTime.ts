/**
 * Wall clocks in a named time zone, for the datetime field: the wire value is
 * a UTC instant, the input shows and reads `YYYY-MM-DDTHH:mm` in the app's
 * zone. An undefined zone is the browser's.
 */

const WALL_CLOCK = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::(\d{2}))?$/;

const formatters = new Map<string, Intl.DateTimeFormat>();

/** The instant's wall clock in the zone, as a datetime-local input value. */
export function wallClockIn(date: Date, timeZone: string | undefined): string {
	const p = timeZone ? partsIn(date, timeZone) : localParts(date);
	const pad = (n: number) => String(n).padStart(2, "0");
	return `${p.year}-${pad(p.month)}-${pad(p.day)}T${pad(p.hour)}:${pad(p.minute)}`;
}

/**
 * The instant a wall clock names in the zone. A clock in a DST gap moves
 * forward by the gap (03:30 on a 03:00 → 04:00 night is 04:30), as Carbon does.
 */
export function instantOfWallClock(local: string, timeZone: string | undefined): Date | null {
	const m = WALL_CLOCK.exec(local);
	if (!m) {
		return null;
	}
	const n = (i: number) => Number(m[i] ?? 0);
	const [year, month, day, hour, minute, second] = [n(1), n(2), n(3), n(4), n(5), n(6)];
	if (!timeZone) {
		const date = new Date(year, month - 1, day, hour, minute, second);
		return Number.isNaN(date.getTime()) ? null : date;
	}
	const asUtc = Date.UTC(year, month - 1, day, hour, minute, second);
	if (Number.isNaN(asUtc)) {
		return null;
	}
	// The offsets a day either side cover any one transition: a clock that
	// one of them reads back is real (the earlier one in a DST overlap), a
	// clock neither does is in a gap and takes the offset before it.
	const before = offsetAt(asUtc - DAY, timeZone);
	const after = offsetAt(asUtc + DAY, timeZone);
	for (const offset of [before, after]) {
		if (offsetAt(asUtc - offset, timeZone) === offset) {
			return new Date(asUtc - offset);
		}
	}
	return new Date(asUtc - before);
}

const DAY = 86_400_000;

interface Parts {
	year: number;
	month: number;
	day: number;
	hour: number;
	minute: number;
	second: number;
}

/** The zone's offset from UTC at an instant, in milliseconds. */
function offsetAt(instant: number, timeZone: string): number {
	const p = partsIn(new Date(instant), timeZone);
	const wall = Date.UTC(p.year, p.month - 1, p.day, p.hour, p.minute, p.second);
	return wall - (instant - (((instant % 1000) + 1000) % 1000));
}

function partsIn(date: Date, timeZone: string): Parts {
	const values: Record<string, number> = {};
	for (const part of formatter(timeZone).formatToParts(date)) {
		if (part.type !== "literal") {
			values[part.type] = Number(part.value);
		}
	}
	return {
		year: values.year ?? 0,
		month: values.month ?? 1,
		day: values.day ?? 1,
		hour: (values.hour ?? 0) % 24,
		minute: values.minute ?? 0,
		second: values.second ?? 0,
	};
}

function localParts(date: Date): Parts {
	return {
		year: date.getFullYear(),
		month: date.getMonth() + 1,
		day: date.getDate(),
		hour: date.getHours(),
		minute: date.getMinutes(),
		second: date.getSeconds(),
	};
}

function formatter(timeZone: string): Intl.DateTimeFormat {
	let f = formatters.get(timeZone);
	if (!f) {
		f = new Intl.DateTimeFormat("en-US", {
			timeZone,
			hourCycle: "h23",
			year: "numeric",
			month: "2-digit",
			day: "2-digit",
			hour: "2-digit",
			minute: "2-digit",
			second: "2-digit",
		});
		formatters.set(timeZone, f);
	}
	return f;
}
