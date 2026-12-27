import type { ActionCtx } from "../actionCtx";

/**
 * What PHP's SoftDeletes gives Eloquent, for the host's query type: the three
 * scopes plus restore/forceDelete by key. `recordQuery` (every row, trashed
 * or not) lets RestoreAction.forRecord / ForceDeleteAction.forRecord check
 * that a page's record is in the trash. `isTrashed` reads a fetched row (e.g.
 * `row.deleted_at != null`): with it, softDeletes() shows restore and force
 * delete only on trashed rows.
 */
export interface SoftDeleteDriver<Q> {
	active(query: Q): Q;
	trashed(query: Q): Q;
	withTrashed(query: Q): Q;
	restore(keys: (string | number)[]): unknown;
	forceDelete(keys: (string | number)[]): unknown;
	recordQuery?(): Q;
	isTrashed?(row: Record<string, unknown>): boolean;
}

/**
 * The trashed keys among `pick.keys`: inside the table holding the action, or
 * inside `pick.query` for a record's own page. The rest never reach the driver.
 */
export function trashedKeys(
	ctx: ActionCtx,
	driver: SoftDeleteDriver<unknown>,
	pick: { keys: (string | number)[]; bulk: boolean; query?: () => unknown },
): Promise<(string | number)[]> {
	const resolve = ctx.data.tableKeys;
	if (resolve === undefined) {
		throw new Error("Restore and force delete run only on a served page.");
	}
	return resolve(pick.keys, {
		bulk: pick.bulk,
		narrow: (query) => driver.trashed(query),
		query: pick.query,
	});
}
