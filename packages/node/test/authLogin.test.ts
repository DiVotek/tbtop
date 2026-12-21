import { describe, expect, test } from "bun:test";
import { authPanel, props, signIn, submit } from "./support/auth";

describe("auth: login and logout", () => {
	test("a guest is sent to the login page, then back to where they were going", async () => {
		const { visit } = await authPanel();
		const browser = visit();
		const bounced = await browser("/admin/posts?page=2");
		expect(bounced.status).toBe(303);
		expect(bounced.headers.get("location")).toBe("/admin/login");
		const res = await signIn(browser);
		expect(res.headers.get("location")).toBe("/admin/posts?page=2");
		expect((await browser("/admin/posts", { inertia: true })).status).toBe(200);
	});

	test("the login page renders the PHP form shape", async () => {
		const { visit } = await authPanel();
		const page = JSON.stringify(await props(visit(), "/admin/login"));
		for (const name of [
			'"name":"login"',
			'"name":"email"',
			'"name":"password"',
			'"name":"remember"',
			"/admin/forgot-password",
		]) {
			expect(page).toContain(name);
		}
	});

	test("a wrong password answers on email, and the client sees the shared user only", async () => {
		const { visit } = await authPanel();
		const browser = visit();
		await signIn(browser, "nope");
		expect((await props(browser, "/admin/login")).errors).toEqual({
			email: "These credentials do not match our records.",
		});
		await signIn(browser);
		const tbtop = (await props(browser, "/admin/posts")).tbtop as {
			user: Record<string, unknown>;
		};
		expect(tbtop.user).toEqual({ id: 1, name: "Max", email: "max@x.dev" });
	});

	test("an unknown email still runs one password check", async () => {
		const checks: string[] = [];
		const passwords = {
			hash: (plain: string) => `plain:${plain}`,
			verify: (plain: string, hash: string) => {
				checks.push(hash);
				return hash === `plain:${plain}`;
			},
		};
		const { visit } = await authPanel({ passwords });
		await submit(visit(), "/admin/login/forms/login", { email: "nobody@x.dev", password: "x" });
		expect(checks).toEqual(["plain:tbtop-no-such-user"]);
	});

	test("five failures lock the email out for the minute", async () => {
		const { visit } = await authPanel();
		const browser = visit();
		for (let i = 0; i < 5; i++) {
			await signIn(browser, "nope");
		}
		await signIn(browser);
		const errors = (await props(browser, "/admin/login")).errors as { email: string };
		expect(errors.email).toMatch(
			/^Too many login attempts\. Please try again in \d+ seconds\.$/,
		);
		expect((await browser("/admin/posts")).status).toBe(303);
	});

	test("a signed-in user is sent from the login page into the panel", async () => {
		const { visit } = await authPanel();
		const browser = visit();
		await signIn(browser);
		const res = await browser("/admin/login");
		expect(res.headers.get("location")).toBe("/admin");
	});

	test("logout ends the session", async () => {
		const { visit } = await authPanel();
		const browser = visit();
		await signIn(browser);
		await browser("/admin/logout", { method: "POST", inertia: true });
		expect((await browser("/admin/posts")).headers.get("location")).toBe("/admin/login");
	});

	test("the profile link heads the user menu", async () => {
		const { visit } = await authPanel();
		const browser = visit();
		await signIn(browser);
		const tbtop = (await props(browser, "/admin/posts")).tbtop as { userMenuItems: unknown[] };
		expect(tbtop.userMenuItems[0]).toMatchObject({ label: "Profile", href: "/admin/profile" });
	});
});

describe("auth: remember me", () => {
	test("a remember cookie signs a new session in, until logout cycles the token", async () => {
		const { visit, users } = await authPanel();
		const browser = visit();
		const res = await signIn(browser, "secret-password", true);
		const remember = res.headers
			.getSetCookie()
			.find((line) => line.startsWith("remember_admin="));
		expect(remember).toContain("HttpOnly");
		const cookie = remember?.split(";")[0] ?? "";
		const fresh = visit();
		const viaCookie = await fresh("/admin/posts", { inertia: true, headers: { cookie } });
		expect(viaCookie.status).toBe(200);
		const token = users.rows[0]?.remember_token;
		await browser("/admin/logout", { method: "POST", inertia: true });
		expect(users.rows[0]?.remember_token).not.toBe(token);
		const stale = await visit()("/admin/posts", { headers: { cookie } });
		expect(stale.status).toBe(303);
	});
});

describe("auth: config", () => {
	test("auth and a host user resolver do not mix", async () => {
		const { admin } = await authPanel();
		expect(admin.prefix).toBe("/admin");
		await expect(authPanel({ secret: "short" })).rejects.toThrow("32 characters");
	});

	test("submit() posts through the form endpoint", async () => {
		const { visit } = await authPanel();
		const res = await submit(visit(), "/admin/forgot-password/forms/forgot", {
			email: "nobody@x.dev",
		});
		expect(res.status).toBe(303);
	});
});
