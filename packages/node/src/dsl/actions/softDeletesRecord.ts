import { trans } from "../../i18n";
import type { ActionBuilder } from "../action";
import type { ActionCtx } from "../actionCtx";
import { Effects } from "../effects";
import type { S } from "../s";
import { type SoftDeleteDriver, trashedKeys } from "./trashedKeys";

/**
 * Restore and force delete of one record outside a table, such as from the
 * record's own page (forRecord in RestoreAction.php / ForceDeleteAction.php).
 * The page binds the key of the record it loaded under its own checks, so no
 * key comes from the request; the action acts only while that record is in
 * the trash (404 otherwise), read through `driver.recordQuery()`.
 */
export interface RecordTrashOptions {
	/** The page's record: the key of the record the page loaded. */
	key: string | number;
	name?: string;
	/** Replaces the default notify, e.g. a redirect back to the list. */
	tail?: () => Effects;
}

type ByKeys = (keys: (string | number)[]) => unknown;

function recordHandler(driver: SoftDeleteDriver<unknown>, key: string | number, fn: ByKeys) {
	const source = driver.recordQuery?.bind(driver);
	if (source === undefined) {
		throw new Error("forRecord needs a SoftDeleteDriver with recordQuery().");
	}
	return async (ctx: ActionCtx) => {
		await fn(await trashedKeys(ctx, driver, { keys: [key], bulk: false, query: source }));
	};
}

export function restoreRecord(
	s: S,
	driver: SoftDeleteDriver<unknown>,
	options: RecordTrashOptions,
): ActionBuilder {
	const run = recordHandler(driver, options.key, (keys) => driver.restore(keys));
	const tail = options.tail ?? (() => Effects.make().notify(trans("restore.notify.success")));
	return s
		.action(options.name ?? "restore")
		.handle(async (ctx) => {
			await run(ctx);
			return tail();
		})
		.label(trans("action.restore"))
		.color("gray");
}

export function forceDeleteRecord(
	s: S,
	driver: SoftDeleteDriver<unknown>,
	options: RecordTrashOptions,
): ActionBuilder {
	const run = recordHandler(driver, options.key, (keys) => driver.forceDelete(keys));
	const tail =
		options.tail ?? (() => Effects.make().notify(trans("force_delete.notify.success")));
	return s
		.action(options.name ?? "forceDelete")
		.handle(async (ctx) => {
			await run(ctx);
			return tail();
		})
		.label(trans("action.force_delete"))
		.color("danger")
		.confirm(trans("force_delete.confirm.title"), trans("force_delete.confirm.body"));
}
