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
 * a tab badge otherwise — else the generic "fix the highlighted fields".
 */
export function validationToastMessage({ schema, data, fields, t }: ToastInput): string {
	const hidden = innermost(schema?.hiddenErrors?.(data, fields) ?? []);
	if (hidden.length === 0) {
		return t("form.submit.validationError");
	}
	const listed = hidden.slice(0, LISTED).map((e) => `${e.label}: ${e.message}`);
	const more = hidden.length > LISTED ? ` (+${hidden.length - LISTED})` : "";
	return t("form.submit.hiddenFieldErrors").replace("{fields}", `${listed.join("; ")}${more}`);
}

/** A repeater's own entry only repeats a row error lifted onto it; keep the row's. */
function innermost(errors: HiddenFieldError[]): HiddenFieldError[] {
	return errors.filter((e) => !errors.some((other) => other.name.startsWith(`${e.name}.`)));
}
