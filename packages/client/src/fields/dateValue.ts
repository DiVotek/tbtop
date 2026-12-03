import { usableTag } from "./daterangeLocale";

/** A calendar day in the admin locale ("3 груд. 2026 р." for uk), never the browser's. */
export function formatDay(date: Date | undefined, locale: string): string {
	if (!date) {
		return "";
	}
	return date.toLocaleDateString(usableTag(locale), { dateStyle: "medium" });
}

/**
 * A date and time in the admin locale. The time zone stays the browser's,
 * like the datetime form input.
 */
export function formatDateTime(date: Date, locale: string): string {
	return date.toLocaleString(usableTag(locale), { dateStyle: "medium", timeStyle: "short" });
}
