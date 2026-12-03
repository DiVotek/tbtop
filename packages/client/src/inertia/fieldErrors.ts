import type { Translate } from "../i18n/i18n";
import { translateValidationMessage } from "../i18n/i18n";

/**
 * Preserve Laravel's dotted key for locale and nested-field UI, while adding
 * the root key consumed by field components.
 */
export function liftNestedErrors(errors: Record<string, string>): Record<string, string> {
	const lifted: Record<string, string> = { ...errors };
	for (const [key, message] of Object.entries(errors)) {
		const root = key.split(".")[0] ?? key;
		if (root !== key && lifted[root] === undefined) {
			lifted[root] = message;
		}
	}
	return lifted;
}

/**
 * Whether `errors[root]` is only liftNestedErrors' copy of a nested error
 * (same message as some `root.*` key) rather than an error of the root's own.
 * The bag carries no marker, so an own root error that happens to read
 * exactly like one of its nested errors counts as lifted too.
 */
export function isLiftedRootError(errors: Record<string, string>, root: string): boolean {
	const message = errors[root];
	if (message === undefined) {
		return false;
	}
	const prefix = `${root}.`;
	return Object.entries(errors).some(
		([key, nested]) => key.startsWith(prefix) && nested === message,
	);
}

/**
 * The error a field that renders its nested errors itself (a repeater, whose
 * rows show `items.0.label`) shows in its own chrome: its own error, never
 * the lifted copy of a nested one.
 */
export function ownFieldError(errors: Record<string, string>, name: string): string | undefined {
	return isLiftedRootError(errors, name) ? undefined : errors[name];
}

/** Shape of a zod (or zod-like) parse error, narrowed structurally. */
export interface ZodLike {
	issues?: { path: (string | number)[]; message: string }[];
}

/**
 * Map a caught zod parse error to a lifted field-error bag. Returns
 * `undefined` when `err` doesn't carry zod issues at all (a non-validation
 * throw the caller should treat differently); returns a (possibly empty)
 * bag when it does. Pass `pathFilter` to scope to a single field (blur-time
 * revalidation); omit it for a full-form pre-flight parse.
 */
export function fieldErrorsFromZodIssues(
	err: unknown,
	t: Translate,
	pathFilter?: (path: (string | number)[]) => boolean,
): Record<string, string> | undefined {
	const issues = (err as ZodLike).issues;
	if (!Array.isArray(issues)) {
		return undefined;
	}
	const fields: Record<string, string> = {};
	for (const issue of issues) {
		if (pathFilter && !pathFilter(issue.path)) {
			continue;
		}
		const name = issue.path.map(String).join(".");
		if (name && fields[name] === undefined) {
			fields[name] = translateValidationMessage(t, issue.message);
		}
	}
	return liftNestedErrors(fields);
}
