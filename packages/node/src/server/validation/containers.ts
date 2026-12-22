/**
 * A translatable field's validated value: only its locale members are rules of
 * their own, so the container is rebuilt from them (Laravel's
 * excludeUnvalidatedArrayKeys) and a junk key such as `title.<b>` is not handed
 * on. Keys of locales the site no longer edits stay, so turning a language off
 * and on again keeps its translations (validatedValue in the Go port).
 */
export function validatedValue(
	value: unknown,
	target: { pattern: string; list: readonly string[] },
	scope: { patterns: string[]; locales: string[] },
): unknown {
	if (
		!target.list.includes("array") ||
		value === null ||
		typeof value !== "object" ||
		Array.isArray(value) ||
		!translatableContainer(target.pattern, scope.patterns, scope.locales)
	) {
		return value;
	}
	const translations = value as Record<string, unknown>;
	const out: Record<string, unknown> = {};
	for (const [key, v] of Object.entries(translations)) {
		const inactive = !scope.locales.includes(key) && LOCALE_KEY.test(key);
		if (inactive && sameShape(v, translations, scope.locales)) {
			out[key] = v;
		}
	}
	return out;
}

/** A locale code: en, uk, pt_BR, zh-Hant. */
const LOCALE_KEY = /^[a-z]{2,3}([_-][A-Za-z0-9]{2,8})?$/;

/** pattern's member rules are one per content locale, as translatableRules writes them. */
function translatableContainer(pattern: string, patterns: string[], locales: string[]): boolean {
	const members = patterns
		.filter((other) => other.startsWith(`${pattern}.`))
		.map((other) => other.slice(pattern.length + 1).split(".")[0] ?? "");
	return (
		locales.length > 0 &&
		members.length > 0 &&
		members.every((locale) => locales.includes(locale)) &&
		locales.every((locale) => patterns.includes(`${pattern}.${locale}`))
	);
}

/**
 * An inactive locale's value is null or of the kind an active locale of the
 * field sent (a string when none did): a kept translation is never a shape
 * the field could not hold.
 */
function sameShape(
	value: unknown,
	translations: Record<string, unknown>,
	locales: string[],
): boolean {
	if (value === null) {
		return true;
	}
	const sent = locales.map((locale) => translations[locale]).find((v) => v != null);
	return jsonKind(value) === (sent === undefined ? "string" : jsonKind(sent));
}

function jsonKind(value: unknown): string {
	if (Array.isArray(value)) {
		return "array";
	}
	if (typeof value === "object") {
		return "object";
	}
	return typeof value === "string" || typeof value === "boolean" ? typeof value : "number";
}
