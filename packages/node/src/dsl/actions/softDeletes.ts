import { trans } from "../../i18n";
import type { ActionBuilder } from "../action";
import { Cond } from "../cond";
import { Effects } from "../effects";
import type { S } from "../s";
import { Tab } from "../table/tab";
import type { TableBuilder } from "../table/table";
import { RecordAction, type RecordFn } from "./record";
import { forceDeleteRecord, restoreRecord } from "./softDeletesRecord";
import { type SoftDeleteDriver, trashedKeys } from "./trashedKeys";

export type { SoftDeleteDriver } from "./trashedKeys";

type ByKeys = (keys: (string | number)[]) => unknown;

const keyOf =
	(driver: SoftDeleteDriver<unknown>, fn: ByKeys): RecordFn =>
	async (ctx) => {
		const key = ctx.key();
		await fn(await trashedKeys(ctx, driver, { keys: key === null ? [] : [key], bulk: false }));
	};
const selectionOf =
	(driver: SoftDeleteDriver<unknown>, fn: ByKeys): RecordFn =>
	async (ctx) => {
		const keys = await trashedKeys(ctx, driver, { keys: ctx.selection, bulk: true });
		if (keys.length > 0) {
			await fn(keys);
		}
	};

/** Restore a trashed row or selection inside the table holding it (RestoreAction.php). */
export const RestoreAction = {
	forRecord: restoreRecord,
	make(s: S, driver: SoftDeleteDriver<unknown>, name = "restore"): ActionBuilder {
		const tail = () => Effects.make().notify(trans("restore.notify.success")).refreshTable();
		return RecordAction.server(s, name, { using: keyOf(driver, driver.restore), tail })
			.label(trans("action.restore"))
			.color("gray");
	},
	bulk(s: S, driver: SoftDeleteDriver<unknown>, name = "restoreSelected"): ActionBuilder {
		const tail = () =>
			Effects.make().notify(trans("restore.notify.bulk_success")).refreshTable();
		return RecordAction.bulk(s, name, { using: selectionOf(driver, driver.restore), tail })
			.label(trans("action.restore"))
			.color("gray");
	},
};

/**
 * Permanently delete a trashed row or selection inside the table holding it;
 * a live row is never reached (ForceDeleteAction.php).
 */
export const ForceDeleteAction = {
	forRecord: forceDeleteRecord,
	make(s: S, driver: SoftDeleteDriver<unknown>, name = "forceDelete"): ActionBuilder {
		const tail = () =>
			Effects.make().notify(trans("force_delete.notify.success")).refreshTable();
		return confirmForce(
			RecordAction.server(s, name, { using: keyOf(driver, driver.forceDelete), tail }),
		);
	},
	bulk(s: S, driver: SoftDeleteDriver<unknown>, name = "forceDeleteSelected"): ActionBuilder {
		const tail = () =>
			Effects.make().notify(trans("force_delete.notify.bulk_success")).refreshTable();
		return confirmForce(
			RecordAction.bulk(s, name, { using: selectionOf(driver, driver.forceDelete), tail }),
		);
	},
};

function confirmForce(action: ActionBuilder): ActionBuilder {
	return action
		.label(trans("action.force_delete"))
		.color("danger")
		.confirm(trans("force_delete.confirm.title"), trans("force_delete.confirm.body"));
}

/**
 * Prepends active/trashed/all tabs and appends restore/force-delete row and
 * bulk actions; call after your own tabs()/rowActions()/bulkActions(). With
 * the driver's `isTrashed`, the row actions show only on trashed rows.
 */
export function softDeletes<Q>(
	table: TableBuilder<Q>,
	s: S,
	options: {
		driver: SoftDeleteDriver<Q>;
		rowActions?: boolean;
		bulkActions?: boolean;
		tabs?: boolean;
	},
): TableBuilder<Q> {
	const opts = { rowActions: true, bulkActions: true, tabs: true, ...options };
	const { driver } = options;
	const loose = driver as SoftDeleteDriver<unknown>;
	if (opts.tabs) {
		table.tabs([...trashedTabs(driver), ...table.tabObjects()]);
	}
	if (opts.rowActions) {
		const existing = (table.optionValue("rowActions") as unknown[] | undefined) ?? [];
		const restore = RestoreAction.make(s, loose);
		const forceDelete = ForceDeleteAction.make(s, loose);
		const isTrashed = driver.isTrashed?.bind(driver);
		if (isTrashed !== undefined) {
			const onlyTrashed = Cond.not(Cond.truthy("_trashed"));
			restore.hiddenIf(onlyTrashed);
			forceDelete.hiddenIf(onlyTrashed);
			table.marksTrashed((row) => isTrashed(row));
		}
		table.set("rowActions", [...existing, restore, forceDelete]);
	}
	if (opts.bulkActions) {
		const existing = (table.optionValue("bulkActions") as unknown[] | undefined) ?? [];
		table.set("bulkActions", [
			...existing,
			RestoreAction.bulk(s, loose),
			ForceDeleteAction.bulk(s, loose),
		]);
	}
	return table;
}

function trashedTabs<Q>(driver: SoftDeleteDriver<Q>): Tab<Q>[] {
	return [
		Tab.make<Q>("active")
			.label(trans("table.tabs.active"))
			.query((q) => driver.active(q)),
		Tab.make<Q>("trashed")
			.label(trans("table.tabs.trashed"))
			.query((q) => driver.trashed(q)),
		Tab.make<Q>("withTrashed")
			.label(trans("table.tabs.all"))
			.query((q) => driver.withTrashed(q)),
	];
}
