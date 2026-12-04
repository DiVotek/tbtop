import { usableTag } from "./daterangeLocale";

/** A calendar day in words, in the admin locale ("3 груд. 2026 р." for uk): the date field trigger. */
export function formatDay(date: Date | undefined, locale: string): string {
	if (!date) {
		return "";
	}
	return date.toLocaleDateString(usableTag(locale), { dateStyle: "medium" });
}

/**
 * A calendar day in digits, in the admin locale ("03.12.2026" for uk), for cells and lists.
 * Pass the app time zone for an instant; leave it out for a day already parsed as local.
 */
export function formatDayNumeric(date: Date, locale: string, timeZone?: string): string {
	return date.toLocaleDateString(usableTag(locale), { ...NUMERIC_DAY, timeZone });
}

/**
 * A date and time in digits, in the admin locale ("03.12.2026, 10:00" for uk),
 * as a wall clock in the app time zone (the browser's when it is unset), like
 * the datetime form input.
 */
export function formatDateTime(date: Date, locale: string, timeZone?: string): string {
	return date.toLocaleString(usableTag(locale), {
		...NUMERIC_DAY,
		timeZone,
		hour: "2-digit",
		minute: "2-digit",
	});
}

const NUMERIC_DAY = { year: "numeric", month: "numeric", day: "numeric" } as const;
