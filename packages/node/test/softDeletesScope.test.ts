import { Database } from "bun:sqlite";
import { beforeEach, describe, expect, test } from "bun:test";
import { Kysely, type SelectQueryBuilder } from "kysely";
import { BunSqliteDialect } from "kysely-bun-sqlite";
import {
	Column,
	createAdmin,
	definePage,
	RestoreAction,
	type SoftDeleteDriver,
	softDeletes,
} from "../src";
import { kyselyDriver } from "../src/adapters/kysely";

/* Restore and force delete act only on trashed rows of the table holding
them, read through its query: the app's driver never sees a key outside. */

interface DB {
	posts: { id: number; title: string; author: number; deleted_at: string | null };
}

const sqlite = new Database(":memory:");
sqlite.run("create table posts (id integer primary key, title text, author int, deleted_at text)");
const db = new Kysely<DB>({ dialect: new BunSqliteDialect({ database: sqlite }) });

type Q = SelectQueryBuilder<DB, "posts", object>;

// The app's driver trusts its keys, as SQLSoftDeletes-style drivers do.
const driver: SoftDeleteDriver<Q> = {
	active: (q) => q.where("deleted_at", "is", null),
	trashed: (q) => q.where("deleted_at", "is not", null),
	withTrashed: (q) => q,
	restore: (keys) =>
		db
			.updateTable("posts")
			.set({ deleted_at: null })
			.where("id", "in", keys.map(Number))
			.execute(),
	forceDelete: (keys) => db.deleteFrom("posts").where("id", "in", keys.map(Number)).execute(),
};

const MINE = 1;
const MINE_LIVE = 2;
const THEIRS = 3;

beforeEach(() => {
	sqlite.run("delete from posts");
	const insert = sqlite.prepare(
		"insert into posts (id, title, author, deleted_at) values (?, ?, ?, ?)",
	);
	insert.run(MINE, "Mine", 1, "2026-12-01");
	insert.run(MINE_LIVE, "Mine live", 1, null);
	insert.run(THEIRS, "Theirs", 2, "2026-12-01");
});

const page = definePage({
	path: "posts",
	title: "Posts",
	view: (s) =>
		s.stack([
			softDeletes(
				s
					.table("posts")
					.columns([Column.make("title").label("Title")])
					.headerActions([
						RestoreAction.make(
							s,
							driver as SoftDeleteDriver<unknown>,
							"restoreFromHeader",
						),
					])
					.query(() => db.selectFrom("posts").where("author", "=", 1) as Q),
				s,
				{ driver },
			),
		]),
});

const admin = createAdmin({
	allowGuests: true,
	prefix: "/admin",
	driver: kyselyDriver(db) as never,
	pages: [page],
});

async function run(action: string, payload: Record<string, unknown>) {
	const res = await admin.handle(
		new Request(`http://x/admin/posts/actions/${action}`, {
			method: "POST",
			body: JSON.stringify({ payload }),
			headers: { "content-type": "application/json", accept: "application/json" },
		}),
	);
	return res?.status;
}

const row = (id: number) => ({ row: { id } });
const bulk = (...ids: number[]) => ({ selection: ids, bulk: { table: "posts" } });

function state(id: number): "live" | "trashed" | "gone" {
	const found = sqlite.query("select deleted_at from posts where id = ?").get(id) as {
		deleted_at: string | null;
	} | null;
	if (found === null) {
		return "gone";
	}
	return found.deleted_at === null ? "live" : "trashed";
}

describe("soft-delete actions keep the table scope (SoftDeletesScopeTest.php)", () => {
	test("restoring a row outside the scope is a 404", async () => {
		expect(await run("restore", row(THEIRS))).toBe(404);
		expect(state(THEIRS)).toBe("trashed");
	});

	test("force-deleting a row outside the scope is a 404", async () => {
		expect(await run("forceDelete", row(THEIRS))).toBe(404);
		expect(state(THEIRS)).toBe("trashed");
	});

	test("force delete never reaches a live row", async () => {
		expect(await run("forceDelete", row(MINE_LIVE))).toBe(404);
		expect(await run("forceDeleteSelected", bulk(MINE_LIVE))).toBe(200);
		expect(state(MINE_LIVE)).toBe("live");
	});

	test("a mixed bulk restore restores only the in-scope rows", async () => {
		expect(await run("restoreSelected", bulk(MINE, THEIRS))).toBe(200);
		expect([state(MINE), state(THEIRS)]).toEqual(["live", "trashed"]);
	});

	test("a mixed bulk force delete removes only the in-scope trashed rows", async () => {
		expect(await run("forceDeleteSelected", bulk(MINE, MINE_LIVE, THEIRS))).toBe(200);
		expect([state(MINE), state(MINE_LIVE), state(THEIRS)]).toEqual(["gone", "live", "trashed"]);
	});

	test("leaving out the bulk table keeps the scope", async () => {
		await run("forceDeleteSelected", { selection: [THEIRS] });
		expect(state(THEIRS)).toBe("trashed");
	});

	test("an in-scope trashed row restores and force-deletes by row", async () => {
		expect(await run("restore", row(MINE))).toBe(200);
		expect(state(MINE)).toBe("live");
		sqlite.run("update posts set deleted_at = '2026-12-02' where id = ?", [MINE]);
		expect(await run("forceDelete", row(MINE))).toBe(200);
		expect(state(MINE)).toBe("gone");
	});

	test("a restore action that belongs to no table rows is a 404", async () => {
		expect(await run("restoreFromHeader", row(MINE))).toBe(404);
		expect(state(MINE)).toBe("trashed");
	});
});
