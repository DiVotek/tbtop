import type { ClientActionContext, FormController } from "../structure/types";

type Bag = Record<string, unknown>;

/**
 * Runs a manual save of `form` after its autosave: a running autosave lands
 * first, none starts while `run` is in progress, and `run` receives what the
 * autosave wrote back (a new lock version), which is newer than the caller's
 * snapshot of the form's data. Without autosave, `run` gets `{}` at once.
 */
export async function afterAutosave<T>(
	form: FormController | undefined,
	run: (written: Bag) => Promise<T>,
): Promise<T> {
	const written = (await form?.settleAutosave?.()) ?? {};
	try {
		return await run(written);
	} finally {
		form?.releaseAutosave?.();
	}
}

/** The action context with `written` merged over its form's data. */
export function withWritten(ctx: ClientActionContext, written: Bag): ClientActionContext {
	if (!ctx.form || Object.keys(written).length === 0) {
		return ctx;
	}
	return { ...ctx, form: { ...ctx.form, data: { ...ctx.form.data, ...written } } };
}
