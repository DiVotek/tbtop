/**
 * Reads what a person typed or pasted into a number field as a number,
 * whichever decimal separator they use. The field is a plain text input
 * (a native number input drops a comma in an English-locale Chrome and
 * steps the value on the mouse wheel), so the reading lives here.
 *
 * Rules, in order:
 * - spaces (incl. no-break and narrow no-break) and apostrophes are digit
 *   grouping and are dropped: "1 299,00", "1'299.00";
 * - when both "," and "." appear, the last one is the decimal separator and
 *   the other is grouping: "1,299.50" and "1.299,50" are both 1299.5;
 * - a separator that appears more than once is grouping: "1,299,000";
 * - grouping must split the integer part into threes, so a typo such as
 *   "1234.599.9" holds no number instead of becoming 12345999;
 * - a single "," or "." is the decimal separator: "12,5" is 12.5 and the
 *   ambiguous "1,299" is 1.299, never 1299.
 */

const GROUP = "[\\s\\u00a0\\u202f',.]";
/** Characters a number draft may hold while it is being typed. */
const DRAFT_CHARS = new RegExp(`^\\s*[+-]?(\\d|${GROUP})*$`);
/** An integer part with digit grouping: "1 299", "1,299,000", "1'299". */
const GROUPED = new RegExp(`^\\d{1,3}(${GROUP}\\d{3})+$`);

export function isNumberDraft(text: string): boolean {
	return DRAFT_CHARS.test(text);
}

/** The draft in canonical form ("1 299,00" → "1299.00"), or null when it holds no number. */
export function canonicalNumber(text: string): string | null {
	const trimmed = text.trim();
	if (!isNumberDraft(trimmed)) {
		return null;
	}
	const sign = trimmed.startsWith("-") ? "-" : "";
	const parts = splitNumber(trimmed.replace(/^[+-]/, ""));
	if (parts === null) {
		return null;
	}
	const [whole, fraction] = parts;
	const head = `${sign}${whole === "" ? "0" : whole}`;
	return fraction === "" ? head : `${head}.${fraction}`;
}

/** The number the draft holds, or null when it holds none (empty, "-", "abc"). */
export function parseNumber(text: string): number | null {
	const canonical = canonicalNumber(text);
	if (canonical === null) {
		return null;
	}
	const value = Number(canonical);
	return Number.isFinite(value) ? value : null;
}

/** Integer and fraction digits of an unsigned draft, or null when it is not a number. */
function splitNumber(body: string): [string, string] | null {
	const decimal = decimalSeparator(body);
	const whole = decimal === -1 ? body : body.slice(0, decimal);
	const fraction = decimal === -1 ? "" : body.slice(decimal + 1);
	if (!/^\d*$/.test(fraction) || !(/^\d*$/.test(whole) || GROUPED.test(whole))) {
		return null;
	}
	const digits = whole.replaceAll(/\D/g, "");
	return digits === "" && fraction === "" ? null : [digits, fraction];
}

/**
 * Index of the decimal separator, or -1: the last "," or "." when it appears
 * only once. Repeated, it is digit grouping ("1,299,000"), and an earlier
 * different one is grouping too ("1.299,50") — splitNumber checks its groups.
 */
function decimalSeparator(text: string): number {
	const last = Math.max(text.lastIndexOf(","), text.lastIndexOf("."));
	if (last === -1) {
		return -1;
	}
	return text.indexOf(text.charAt(last)) === last ? last : -1;
}
