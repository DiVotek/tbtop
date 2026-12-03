import type { Translate } from "../i18n/i18n";
import type { FormSchema, HiddenFieldError } from "./types";

const LISTED = 3;

interface ToastInput {
	schema: FormSchema | undefined;
	data: unknown;
	/** The field errors just applied, keyed by dotted field path. */
	fields: Record<string, string>;
	t: Translate;
}

/**
 * The toast for a submit blocked by field errors. When some of them sit on
 * fields the form hides (hiddenIf), they are named — the user would see only
 * a tab badge otherwise — followed by the generic "fix the highlighted
 * fields" when visible fields failed too; else the generic line alone.
 */
export function validationToastMessage({ schema, data, fields, t }: ToastInput): string {
	const hidden = innermost(schema?.hiddenErrors?.(data, fields) ?? []);
	if (hidden.length === 0) {
		return t("form.submit.validationError");
	}
	const listed = hidden.slice(0, LISTED).map((e) => `${e.label}: ${e.message}`);
	const more = hidden.length > LISTED ? ` (+${hidden.length - LISTED})` : "";
	// A replacer, so a `$` in a message is not read as a pattern.
	const named = t("form.submit.hiddenFieldErrors").replace(
		"{fields}",
		() => `${listed.join("; ")}${more}`,
	);
	return hasVisibleErrors(fields, hidden)
		? `${endSentence(named)} ${t("form.submit.validationError")}`
		: named;
}

function endSentence(text: string): string {
	return /[.!?…]$/.test(text) ? text : `${text}.`;
}

/** An error key no hidden field accounts for — itself, or a root lifted from one. */
function hasVisibleErrors(fields: Record<string, string>, hidden: HiddenFieldError[]): boolean {
	return Object.keys(fields).some(
		(key) => !hidden.some((e) => e.name === key || e.name.startsWith(`${key}.`)),
	);
}

/** A repeater's own entry only repeats a row error lifted onto it; keep the row's. */
function innermost(errors: HiddenFieldError[]): HiddenFieldError[] {
	return errors.filter((e) => !errors.some((other) => other.name.startsWith(`${e.name}.`)));
}
