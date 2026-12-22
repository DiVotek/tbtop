import { currentContext } from "../dsl/context";
import { trans } from "../i18n";
import en from "./lang/en.json";
import uk from "./lang/uk.json";

/**
 * Strings PHP takes from Laravel's own lang files (auth.php, passwords.php),
 * under the keys the Go port uses. A host overrides them through `messages`.
 */
const LARAVEL: Record<string, Record<string, string>> = { en, uk };

/** __(): the request's messages, then the bundled strings, then Laravel's. */
export function t(key: string, replace: Record<string, string | number> = {}): string {
	const { messages, locale } = currentContext();
	const fallback = LARAVEL[locale]?.[key] ?? LARAVEL.en?.[key];
	if (messages[key] !== undefined || fallback === undefined) {
		return trans(key, replace);
	}
	return Object.entries(replace).reduce(
		(text, [name, value]) => text.replaceAll(`:${name}`, String(value)),
		fallback,
	);
}

const CATEGORIES: Intl.LDMLPluralRule[] = ["zero", "one", "two", "few", "many", "other"];

/** trans_choice(): the form `|`-separated in the order of the locale's plural categories. */
export function choice(key: string, count: number): string {
	const { locale } = currentContext();
	const forms = t(key, { count }).split("|");
	const rules = new Intl.PluralRules(locale);
	const order = CATEGORIES.filter((category) =>
		rules.resolvedOptions().pluralCategories.includes(category),
	);
	const index = Math.min(order.indexOf(rules.select(count)), forms.length - 1);
	return forms[Math.max(index, 0)] ?? "";
}
