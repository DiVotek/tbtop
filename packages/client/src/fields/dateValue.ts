import { usableTag } from "./daterangeLocale";

/** A calendar day in words, in the admin locale ("3 груд. 2026 р." for uk): the date field trigger. */
export function formatDay(date: Date | undefined, locale: string): string {
	if (!date) {
		return "";
	}
	return date.toLocaleDateString(usableTag(locale), { dateStyle: "medium" });
}

/** A calendar day in digits, in the admin locale ("03.12.2026" for uk), for cells and lists. */
export function formatDayNumeric(date: Date, locale: string): string {
	return date.toLocaleDateString(usableTag(locale), NUMERIC_DAY);
}

/**
 * A date and time in digits, in the admin locale ("03.12.2026, 10:00" for uk).
 * The time zone stays the browser's, like the datetime form input.
 */
export function formatDateTime(date: Date, locale: string): string {
	return date.toLocaleString(usableTag(locale), {
		...NUMERIC_DAY,
		hour: "2-digit",
		minute: "2-digit",
	});
}

const NUMERIC_DAY = { year: "numeric", month: "numeric", day: "numeric" } as const;
