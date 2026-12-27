import type { FormDataConvertible, HttpExceptionResponse, VisitOptions } from "@inertiajs/core";
import { router } from "@inertiajs/react";
import { lookupForm } from "../structure/formRegistry";
import { normalizeFormRecord } from "../structure/normalizeFormRecord";
import type { ClientActionContext, FormSubmission, StructureNode } from "../structure/types";
import { afterAutosave } from "./afterAutosave";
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
	return async (ctx) => {
		const mounted = target.remote ? lookupForm(formName) : undefined;
		if (target.remote && !mounted) {
			throw new Error(`Form "${formName}" is not on this page.`);
		}
		const form = mounted ? mounted.handle : ctx.form;
		const node = mounted ? mounted.node : target.formNode;
		await afterAutosave(form, (written) => {
			const data = serializeFormData({ ...form?.data, ...written }, node) as Record<
				string,
				FormDataConvertible
			>;
			const submission = form?.beginSubmit?.();
			return new Promise<void>((resolve, reject) => {
				router.post(
					`${basePath}/forms/${formName}`,
					data,
					visitOptions({
						basePath,
						formName,
						form,
						node,
						submission,
						ctx,
						resolve,
						reject,
					}),
				);
			});
		});
	};
}

interface VisitInput {
	basePath: string;
	formName: string;
	form: ClientActionContext["form"];
	node?: StructureNode;
	submission?: FormSubmission;
	ctx: ClientActionContext;
	resolve: () => void;
	reject: (reason: unknown) => void;
}

function visitOptions(input: VisitInput): VisitOptions {
	const { basePath, formName, form, node, submission, ctx, resolve, reject } = input;
	return {
		preserveScroll: true,
		preserveState: true,
		onBeforeUpdate: (page) => {
			if (pageBasePath(page.url) !== basePath) {
				submission?.finish();
			} else if (!Object.keys(page.props.errors ?? {}).length) {
				submission?.prepare(
					normalizeFormRecord((page.props.data as FormRecords | undefined)?.[formName]),
				);
			}
		},
		onSuccess: (page) => {
			settleSubmittedForm(form, page.flash, {
				secretFields: secretFieldNames(node),
				commit: submission?.commit,
				finish: submission?.finish,
				modal: ctx.modal,
			});
			resolve();
		},
		onError: (errors) => reject({ errors: liftNestedErrors(errors) }),
		// An error page (413, 500, a proxy's) or no response: reject, so the
		// action toasts and Save is enabled again; false skips Inertia's modal.
		onHttpException: (response) => {
			reject(new Error(httpFailureMessage(response, ctx.t("entity.save.failed"))));
			return false;
		},
		onNetworkError: () => {
			reject(new Error(ctx.t("entity.save.failed")));
			return false;
		},
		// A visit cancelled or interrupted settles too, so nothing waits on it.
		onFinish: () => {
			submission?.finish();
			resolve();
		},
	};
}

/**
 * The server's own `message` when the failed response carries one as JSON,
 * else the fallback: an HTML error page is not shown in a toast.
 */
export function httpFailureMessage(response: HttpExceptionResponse, fallback: string): string {
	const body = typeof response.data === "string" ? parseJson(response.data) : response.data;
	const message =
		body && typeof body === "object" ? (body as { message?: unknown }).message : undefined;
	return typeof message === "string" && message.trim() !== "" ? message : fallback;
}

function parseJson(text: string): unknown {
	try {
		return JSON.parse(text);
	} catch {
		return undefined;
	}
}
