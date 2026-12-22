import { Database } from "bun:sqlite";
import { describe, expect, test } from "bun:test";
import { Kysely } from "kysely";
import { BunSqliteDialect } from "kysely-bun-sqlite";
import { createAdmin, definePage } from "../src";
import { kyselyUsers } from "../src/adapters/kysely";
import { hasher, SECRET, signIn } from "./support/auth";
import { browser } from "./support/browser";

/** Laravel's users table after Fortify's two-factor migration. */
async function laravelUsers() {
	const sqlite = new Database(":memory:");
	sqlite.run(`create table users (
		id integer primary key, name text not null, email text not null unique, email_verified_at text,
		password text not null, remember_token text, two_factor_secret text, two_factor_recovery_codes text,
		two_factor_confirmed_at text, two_factor_last_used_step integer, created_at text, updated_at text)`);
	const password = await hasher.hash("secret-password");
	sqlite.run("insert into users (name, email, password) values ('Max', 'max@x.dev', ?)", [
		password,
	]);
	return new Kysely<Record<string, never>>({
		dialect: new BunSqliteDialect({ database: sqlite }),
	});
}

describe("kyselyUsers", () => {
	test("finds by id and email; a guarded update applies only while the guard holds", async () => {
		const users = kyselyUsers(await laravelUsers());
		expect((await users.findByEmail("max@x.dev"))?.name).toBe("Max");
		const guard = { column: "two_factor_last_used_step", below: 10 };
		expect(await users.update(1, { two_factor_last_used_step: 10 }, guard)).toBe(true);
		expect(await users.update(1, { two_factor_last_used_step: 10 }, guard)).toBe(false);
		expect(
			await users.update(
				1,
				{ remember_token: "b" },
				{ column: "remember_token", equals: null },
			),
		).toBe(true);
		expect(
			await users.update(
				1,
				{ remember_token: "c" },
				{ column: "remember_token", equals: "a" },
			),
		).toBe(false);
		expect((await users.find(1))?.updated_at).toBeString();
	});

	test("the login signs in against the table and writes the remember token", async () => {
		const db = await laravelUsers();
		const admin = createAdmin({
			prefix: "/admin",
			pages: [definePage({ path: "posts", title: "Posts", view: (s) => s.displayText("x") })],
			auth: { users: kyselyUsers(db), passwords: hasher, secret: SECRET },
		});
		const visit = browser(admin);
		const res = await signIn(visit, "secret-password", true);
		expect(res.headers.get("location")).toBe("/admin");
		expect((await kyselyUsers(db).find(1))?.remember_token).toHaveLength(60);
	});
});
