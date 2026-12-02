import { useCallback, useRef } from "react";
import type { Translate } from "../i18n/i18n";
import { useTranslation } from "../i18n/i18n";
import {
	fieldErrorsFromZodIssues,
	isLiftedRootError,
	liftNestedErrors,
} from "../inertia/fieldErrors";
import { useNearestFormHandle } from "./formContext";
import type { FormControllerInternal } from "./formController";
import { afterPointerRelease } from "./pointerSettle";

type Errors = Record<string, string>;

/**
 * Which error keys a revalidation owns: `deep` is the path and everything
 * under it (a sub-field blur, `items.0.label` plus its locale keys); `own`
 * is the path's key alone (a repeater's min/max/required after a row was
 * added or removed — its rows' errors are left to their own blurs).
 */
export type RevalidateScope = "deep" | "own";

/** An error path and how much under it a revalidation owns. */
export interface ErrorTarget {
	path: string;
	scope: RevalidateScope;
}

/**
 * Blur-time revalidation of a top-level field: drops `name` and `name.*`
 * errors and re-applies the client schema's current issues for that root.
 */
export function revalidateField(ctrl: FormControllerInternal, name: string, t: Translate): void {
	if (!ctrl.schema || !ctrl.changedFields.includes(name)) {
		return;
	}
	try {
		ctrl.schema.parse(ctrl.data);
		applyErrors(ctrl, rescopeErrors(ctrl.fieldErrors, { path: name, scope: "deep" }, {}));
	} catch (err) {
		const fields = fieldErrorsFromZodIssues(err, t, (path) => path[0] === name);
		if (fields !== undefined) {
			applyErrors(
				ctrl,
				rescopeErrors(ctrl.fieldErrors, { path: name, scope: "deep" }, fields),
			);
		}
	}
}

/**
 * Revalidates a nested path (`items.0.label`, or a nested repeater's own
 * `items.0.children`) without touching sibling rows' errors. The root's
 * lifted copy is recomputed, so it never outlives the error it mirrors.
 */
export function revalidatePath(
	ctrl: FormControllerInternal,
	target: ErrorTarget,
	t: Translate,
): void {
	if (!ctrl.schema || !ctrl.changedFields.includes(rootOf(target.path))) {
		return;
	}
	try {
		ctrl.schema.parse(ctrl.data);
		applyErrors(ctrl, rescopeErrors(ctrl.fieldErrors, target, {}));
	} catch (err) {
		const inScope = scopeMatcher(target);
		const fields = fieldErrorsFromZodIssues(err, t, (p) => inScope(p.map(String).join(".")));
		if (fields !== undefined) {
			applyErrors(ctrl, rescopeErrors(ctrl.fieldErrors, target, fields));
		}
	}
}

/**
 * Returns a stable `(path, scope) => void` bound to the nearest form. It
 * reads the controller through a ref, so a run deferred past a pointer press
 * sees the data and errors of the latest render, not the blur's.
 */
export function useRevalidatePath(): (path: string, scope: RevalidateScope) => void {
	const ctrl = useNearestFormHandle();
	const t = useTranslation();
	const latest = useRef({ ctrl, t });
	latest.current = { ctrl, t };
	return useCallback((path: string, scope: RevalidateScope) => {
		afterPointerRelease(() => {
			const { ctrl: current, t: translate } = latest.current;
			if (current) {
				revalidatePath(current, { path, scope }, translate);
			}
		});
	}, []);
}

/**
 * The next error bag: keys in scope are replaced by `fresh` (filtered to the
 * scope), keys outside it are kept, and the root's lifted copy is rebuilt
 * from whatever nested errors remain. A root error of its own is kept
 * unless the scope covers it.
 */
export function rescopeErrors(errors: Errors, target: ErrorTarget, fresh: Errors): Errors {
	const root = rootOf(target.path);
	const inScope = scopeMatcher(target);
	const next: Errors = {};
	for (const [key, message] of Object.entries(errors)) {
		if (!inScope(key)) {
			next[key] = message;
		}
	}
	if (isLiftedRootError(errors, root)) {
		delete next[root];
	}
	for (const [key, message] of Object.entries(fresh)) {
		if (inScope(key)) {
			next[key] = message;
		}
	}
	return liftNestedErrors(next);
}

function applyErrors(ctrl: FormControllerInternal, next: Errors): void {
	const keys = new Set([...Object.keys(ctrl.fieldErrors), ...Object.keys(next)]);
	for (const key of keys) {
		if (ctrl.fieldErrors[key] !== next[key]) {
			ctrl.setFieldError(key, next[key] ?? null);
		}
	}
}

function scopeMatcher({ path, scope }: ErrorTarget): (key: string) => boolean {
	const prefix = `${path}.`;
	return scope === "own"
		? (key) => key === path
		: (key) => key === path || key.startsWith(prefix);
}

function rootOf(path: string): string {
	return path.split(".")[0] ?? path;
}
