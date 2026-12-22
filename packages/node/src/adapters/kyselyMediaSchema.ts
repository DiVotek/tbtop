import type { Kysely } from "kysely";
import type { KyselyMediaOptions } from "./kyselyMedia";

type Db = Kysely<Record<string, Record<string, unknown>>>;

type Dialect = "sqlite" | "postgres" | "mysql";

/** The id column's type per dialect: Laravel's `$table->id()`. */
function idColumn(dialect: Dialect) {
	const types = { sqlite: "integer", postgres: "bigserial", mysql: "bigint" } as const;
	return {
		type: types[dialect],
		build: <C extends { primaryKey(): C; autoIncrement(): C; unsigned(): C }>(c: C) => {
			if (dialect === "postgres") {
				return c.primaryKey();
			}
			return dialect === "mysql"
				? c.unsigned().primaryKey().autoIncrement()
				: c.primaryKey().autoIncrement();
		},
		/** A column that references an id: Laravel's `foreignId()`. */
		refType: dialect === "postgres" ? "bigint" : types[dialect],
		ref: <C extends { unsigned(): C }>(c: C) => (dialect === "mysql" ? c.unsigned() : c),
	};
}

function detect(db: Db): Dialect {
	const name = db.getExecutor().adapter.constructor.name.toLowerCase();
	if (name.includes("postgres")) {
		return "postgres";
	}
	return name.includes("mysql") ? "mysql" : "sqlite";
}

/**
 * Creates tbtop_media_folders and tbtop_media as the PHP package's
 * migrations do (all four of them); a table that exists is left alone.
 */
export async function createMediaTables<DB>(
	db: Kysely<DB>,
	options: KyselyMediaOptions & { dialect?: Dialect } = {},
): Promise<void> {
	const k = db as unknown as Db;
	const table = options.table ?? "tbtop_media";
	const folders = options.foldersTable ?? "tbtop_media_folders";
	const id = idColumn(options.dialect ?? detect(k));
	const json = options.dialect === "postgres" || detect(k) === "postgres" ? "jsonb" : "text";
	await k.schema
		.createTable(folders)
		.ifNotExists()
		.addColumn("id", id.type, id.build)
		.addColumn("name", "varchar(255)", (c) => c.notNull())
		.addColumn("parent_id", id.refType, (c) =>
			id.ref(c).references(`${folders}.id`).onDelete("set null"),
		)
		.addColumn("created_at", "timestamp")
		.addColumn("updated_at", "timestamp")
		.execute();
	await k.schema
		.createTable(table)
		.ifNotExists()
		.addColumn("id", id.type, id.build)
		.addColumn("folder_id", id.refType, (c) =>
			id.ref(c).references(`${folders}.id`).onDelete("set null"),
		)
		.addColumn("name", "varchar(255)", (c) => c.notNull())
		.addColumn("disk", "varchar(255)", (c) => c.notNull())
		.addColumn("path", "varchar(255)", (c) => c.notNull())
		.addColumn("mime", "varchar(100)", (c) => c.notNull())
		.addColumn("size", "bigint", (c) => c.notNull())
		.addColumn("width", "integer")
		.addColumn("height", "integer")
		.addColumn("sizes", json)
		.addColumn("alt", "varchar(255)")
		.addColumn("description", "text")
		.addColumn("tags", json)
		.addColumn("created_at", "timestamp")
		.addColumn("updated_at", "timestamp")
		.execute();
}
