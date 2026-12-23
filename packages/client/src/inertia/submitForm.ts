import type { FormDataConvertible } from "@inertiajs/core";
import { router } from "@inertiajs/react";
import { lookupForm } from "../structure/formRegistry";
import { normalizeFormRecord } from "../structure/normalizeFormRecord";
import type { ClientActionContext, StructureNode } from "../structure/types";
import { settleSubmittedForm } from "./effects";
import { liftNestedErrors } from "./fieldErrors";
import { pageBasePath } from "./pageBasePath";
import { secretFieldNames, serializeFormData } from "./serializeFormData";

type FormRecords = Record<string, unknown>;

/**
 * The enclosing form's node, or `remote` for submit(name) aimed at a form the
 * action does not sit in: that form is then read from the mounted-form registry.
 */
export interface SubmitTarget {
	formNode?: StructureNode;
	remote?: boolean;
}

export function submitHandler(
	basePath: string,
	formName: string,
	target: SubmitTarget,
): (ctx: ClientActionContext) => Promise<void> {
	return (ctx) =>
		new Promise<void>((resolve, reject) => {
			const mounted = target.remote ? lookupForm(formName) : undefined;
			if (target.remote && !mounted) {
				reject(new Error(`Form "${formName}" is not on this page.`));
				return;
			}
			const form = mounted ? mounted.handle : ctx.form;
			const node = mounted ? mounted.node : target.formNode;
			const data = serializeFormData(form?.data ?? {}, node) as Record<
				string,
				FormDataConvertible
			>;
			const submission = form?.beginSubmit?.();
			router.post(`${basePath}/forms/${formName}`, data, {
				preserveScroll: true,
				preserveState: true,
				onBeforeUpdate: (page) => {
					if (pageBasePath(page.url) !== basePath) {
						submission?.finish();
					} else if (!Object.keys(page.props.errors ?? {}).length) {
						submission?.prepare(
							normalizeFormRecord(
								(page.props.data as FormRecords | undefined)?.[formName],
							),
						);
					}
				},
				onSuccess: (page) => {
					settleSubmittedForm(form, page.flash, {
						secretFields: secretFieldNames(node),
						commit: submission?.commit,
						finish: submission?.finish,
					});
					resolve();
				},
				onError: (errors) => reject({ errors: liftNestedErrors(errors) }),
				onFinish: () => submission?.finish(),
			});
		});
}
