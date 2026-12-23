import type { S, TableBuilder, TableKeys } from "../dsl";
import { pluckKeys } from "./bulkSelection";
import { keyOf } from "./driver";
import { type EndpointCtx, requireDriver } from "./endpoints/types";
import { notFound } from "./http";

/**
 * TableKeys for the action `name` (TrashedRecords.php): its keys are read back
 * through the query of the table holding it, so a key from the request outside
 * the table's scope never reaches the app's driver.
 */
export function tableKeysFor(ctx: EndpointCtx, name: string): TableKeys {
	return async (keys, { bulk, narrow }) => {
		const table = holdingTable(ctx.resolved.s, name, bulk);
		const query = table?.queryClosure();
		if (query === undefined) {
			throw notFound(`Action "${name}" belongs to no table on this page.`);
		}
		const driver = requireDriver(ctx.options);
		const narrowed = narrow(query() as never);
		const found =
			keys.length === 0
				? []
				: await pluckKeys(
						driver,
						driver.where(narrowed, { field: keyOf(driver), op: "in", value: keys }),
					);
		if (!bulk && found.length === 0) {
			throw notFound("No record with this key in the table.");
		}
		return found;
	};
}

function holdingTable(s: S, name: string, bulk: boolean): TableBuilder | null {
	for (const tableName of s.collectedTables().keys()) {
		const table = s.reachableTable(tableName);
		if (table !== null && (bulk ? table.hasBulkAction(name) : table.hasRowAction(name))) {
			return table;
		}
	}
	return null;
}
