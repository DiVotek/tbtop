/**
 * Mounted forms by name, so an action outside a form — a page header Save
 * with submit('post'), or a button in another form — reaches the form it
 * targets: its values, its schema gate and its error display. The nearest
 * enclosing form is still read from context; this only serves submit(form).
 */
import { useEffect } from "react";
import type { FormControllerInternal } from "./formController";
import type { StructureNode } from "./types";

export interface RegisteredForm {
	handle: FormControllerInternal;
	node: StructureNode;
}

const mounted = new Map<string, RegisteredForm>();

export function lookupForm(name: string | undefined): RegisteredForm | undefined {
	return name ? mounted.get(name) : undefined;
}

/** Registers the form while mounted; the latest mount of a name wins. */
export function useRegisterForm(
	name: string | undefined,
	handle: FormControllerInternal,
	children: StructureNode[] | undefined,
): void {
	useEffect(() => {
		if (!name) {
			return;
		}
		const entry: RegisteredForm = {
			handle,
			node: { kind: "form", name, options: { children }, meta: {} },
		};
		mounted.set(name, entry);
		return () => {
			if (mounted.get(name) === entry) {
				mounted.delete(name);
			}
		};
	}, [name, handle, children]);
}
