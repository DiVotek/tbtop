import { type Kysely, sql } from "kysely";
import type { AuthUserRow, AuthUserStore, UpdateGuard } from "../auth/config";

export interface KyselyUsersOptions {
	/** Default `users`, Laravel's table with Fortify's two-factor columns. */
	table?: string;
	/** Touch `updated_at` on every write (default true, as Eloquent does): the column must exist. */
	timestamps?: boolean;
}

type Db = Kysely<Record<string, AuthUserRow>>;

/** `updated_at` as Laravel writes it; a table without the column sets `timestamps: false`. */
const stamp = () => new Date().toISOString().slice(0, 19).replace("T", " ");

/**
 * The auth pages' users on a Laravel `users` table, so a Node panel and a
 * Laravel app sign in the same accounts. Emails match as the database compares them.
 */
export function kyselyUsers<DB, U extends AuthUserRow = AuthUserRow>(
	db: Kysely<DB>,
	options: KyselyUsersOptions = {},
): AuthUserStore<U> {
	const table = options.table ?? "users";
	const k = db as unknown as Db;
	const one = async (column: "id" | "email", value: unknown) =>
		((await k
			.selectFrom(table)
			.selectAll()
			.where(column, "=", value as never)
			.executeTakeFirst()) ?? null) as U | null;
	return {
		find: (id) => one("id", id),
		findByEmail: (email) => one("email", email),
		async update(id, patch, when) {
			let query = k
				.updateTable(table)
				.set(
					(options.timestamps === false
						? patch
						: { ...patch, updated_at: stamp() }) as never,
				)
				.where("id", "=", id as never);
			if (when !== undefined) {
				query = query.where(guardSql(when));
			}
			const result = await query.executeTakeFirst();
			return Number(result.numUpdatedRows) === 1;
		},
	};
}

function guardSql(when: UpdateGuard) {
	const column = sql.ref(when.column);
	if (when.below !== undefined) {
		return sql<boolean>`(${column} is null or ${column} < ${when.below})`;
	}
	return when.equals === null || when.equals === undefined
		? sql<boolean>`${column} is null`
		: sql<boolean>`${column} = ${when.equals}`;
}
