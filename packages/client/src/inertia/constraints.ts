import { resolvePaths } from "./resolvePaths";

export interface FieldConstraints {
	required?: boolean;
	min?: number;
	max?: number;
	email?: boolean;
	url?: boolean;
	integer?: boolean;
	/** The value must be a number or a numeric string (a number field always sets it). */
	numeric?: boolean;
	regex?: string;
	in?: string[];
	normalizeValue?: (value: unknown) => unknown;
}

interface Issue {
	path: (string | number)[];
	message: string;
}

const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;
// Laravel's `url` needs `scheme://` and no whitespace; the scheme whitelist stays server-side.
const URL_RE = /^[a-z][a-z\d+.-]*:\/\/\S+$/i;

/**
 * Compiles wire constraints into a zod-shaped `{ parse }` validator
 * (throws `{ issues }`), so the ported form blur-validation works
 * without a zod dependency. The server re-validates regardless.
 */
export function compileConstraints(byField: Record<string, FieldConstraints>): {
	parse: (input: unknown) => unknown;
} {
	return {
		parse(input: unknown): unknown {
			const issues = Object.entries(byField).flatMap(([name, rules]) =>
				issuesFor(input, name, rules),
			);
			if (issues.length > 0) {
				throw { issues };
			}
			return input;
		},
	};
}

function issuesFor(input: unknown, name: string, rules: FieldConstraints): Issue[] {
	const issues: Issue[] = [];
	for (const { path, value } of resolvePaths(input, name.split("."))) {
		const normalized = rules.normalizeValue ? rules.normalizeValue(value) : value;
		const message = checkField(normalized, rules);
		if (message) {
			issues.push({ path, message });
		}
	}
	return issues;
}

/**
 * Messages are i18n KEYS (validation.*), not display text — compileConstraints
 * runs outside React (no useTranslation hook available at materialize time),
 * so translation happens once, at the single point each caller turns an issue
 * into a displayed fieldError (formBlock's revalidateField, actionBlock's
 * applyZodIssues). A parameterized key carries its value as a ":value" suffix
 * (e.g. "validation.min:5") since the Issue.message wire shape is a plain
 * string shared with consumer-authored zod schemas — the translator (see
 * translateValidationMessage in i18n.tsx) splits on ":" and interpolates
 * {min}/{max} into the looked-up template, matching the {count}-style
 * convention used elsewhere (e.g. field.repeater.items).
 */
export function checkField(value: unknown, c: FieldConstraints): string | null {
	const empty = value === undefined || value === null || value === "";
	const blank = empty || (Array.isArray(value) && value.length === 0) || isBlankRecord(value);
	if (blank && c.required) {
		return "validation.required";
	}
	// `[]` is still present for size rules (Laravel fails `min:2` on it).
	return empty ? null : checkPresent(value, c);
}

/**
 * A keyvalue with no pairs ({}) or a daterange with neither end
 * ({from: null, to: null}) is as empty as "" for `required`: the server says so
 * too, the client used to let it through until the round trip.
 */
function isBlankRecord(value: unknown): boolean {
	// Plain records only: a File, Blob or Date is a value.
	if (!value || typeof value !== "object" || Object.getPrototypeOf(value) !== Object.prototype) {
		return false;
	}
	return Object.values(value).every((v) => v === undefined || v === null || v === "");
}

function checkPresent(value: unknown, c: FieldConstraints): string | null {
	if (c.numeric && typeof value !== "number" && !isNumericString(String(value))) {
		return "validation.numeric";
	}
	return checkSize(value, c) ?? checkFormat(value, c);
}

/**
 * Laravel's size: arrays (repeaters, tags) by item count; numbers by value;
 * a numeric string by value only under a numeric rule (`integer` is the one
 * the wire carries); else by char length.
 */
function sizeOf(value: unknown, c: FieldConstraints): number {
	if (typeof value === "number") {
		return value;
	}
	if (Array.isArray(value)) {
		return value.length;
	}
	const str = String(value);
	if (c.integer && isNumericString(str)) {
		return Number(str);
	}
	return str.length;
}

function isNumericString(str: string): boolean {
	return str.trim() !== "" && Number.isFinite(Number(str));
}

function checkSize(value: unknown, c: FieldConstraints): string | null {
	const size = sizeOf(value, c);
	if (c.min !== undefined && size < c.min) {
		return `validation.min:${c.min}`;
	}
	if (c.max !== undefined && size > c.max) {
		return `validation.max:${c.max}`;
	}
	return null;
}

function checkFormat(value: unknown, c: FieldConstraints): string | null {
	if (c.integer && !Number.isInteger(Number(value))) {
		return "validation.integer";
	}
	const textIssue = checkText(String(value), c);
	if (textIssue) {
		return textIssue;
	}
	if (c.in && !inAllowed(value, c.in)) {
		return "validation.in";
	}
	return null;
}

function checkText(str: string, c: FieldConstraints): string | null {
	if (c.email && !EMAIL_RE.test(str)) {
		return "validation.email";
	}
	if (c.url && !URL_RE.test(str)) {
		return "validation.url";
	}
	if (c.regex && !matchesPattern(c.regex, str)) {
		return "validation.regex";
	}
	return null;
}

// A PCRE-only pattern (possessive quantifier, inline flags…) JS cannot
// compile passes here: the server is the gate and reports it on submit.
function matchesPattern(pattern: string, str: string): boolean {
	try {
		return new RegExp(pattern).test(str);
	} catch {
		return true;
	}
}

// Multi-value fields (multiple select, tags, checkbox list) are checked per element,
// mirroring the server's `field.*` placement of `in`.
function inAllowed(value: unknown, allowed: string[]): boolean {
	if (Array.isArray(value)) {
		return value.every((item) => allowed.includes(String(item)));
	}
	return allowed.includes(String(value));
}
