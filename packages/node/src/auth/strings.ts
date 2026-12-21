import { currentContext } from "../dsl/context";
import { trans } from "../i18n";

/**
 * Strings PHP takes from Laravel's own lang files (auth.php, passwords.php),
 * under the keys the Go port uses. A host overrides them through `messages`.
 */
const LARAVEL: Record<string, Record<string, string>> = {
	en: {
		"auth.login.failed": "These credentials do not match our records.",
		"auth.login.throttle": "Too many login attempts. Please try again in :seconds seconds.",
		"auth.reset.invalid": "This password reset token is invalid.",
		"auth.reset.done": "Your password has been reset.",
		"auth.profile.current_required": "The current password field is required.",
		"auth.profile.wrong_password": "The provided password is incorrect.",
		"auth.profile.email_lowercase": "The email field must be lowercase.",
		"auth.profile.email_taken": "The email has already been taken.",
	},
	uk: {
		"auth.login.failed": "Ці облікові дані не збігаються з нашими записами.",
		"auth.login.throttle": "Забагато спроб входу. Спробуйте ще раз через :seconds секунд.",
		"auth.reset.invalid": "Цей токен скидання пароля недійсний.",
		"auth.reset.done": "Ваш пароль скинуто.",
		"auth.profile.current_required": "Поле поточного пароля обов'язкове.",
		"auth.profile.wrong_password": "Вказано неправильний пароль.",
		"auth.profile.email_lowercase": "Email має бути в нижньому регістрі.",
		"auth.profile.email_taken": "Такий email уже зайнятий.",
	},
};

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
