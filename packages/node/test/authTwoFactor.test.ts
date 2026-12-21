import { afterEach, describe, expect, setSystemTime, test } from "bun:test";
import { recoveryCodes } from "../src/auth/twoFactor/codes";
import { action, authPanel, currentCode, props, signIn, submit } from "./support/auth";
import type { Visit } from "./support/browser";

afterEach(() => setSystemTime());

/** Signs in and turns the factor on from the profile, as a user would. */
async function enrolled() {
	const panel = await authPanel({ twoFactor: true });
	const browser = panel.visit();
	await signIn(browser);
	await submit(browser, "/admin/profile/forms/two_factor_enable", {
		current_password: "secret-password",
	});
	const confirmPage = JSON.stringify(await props(browser, "/admin/profile"));
	expect(confirmPage).toContain('"name":"two_factor_confirm"');
	expect(confirmPage).toContain("data:image/svg+xml;base64,");
	const row = panel.users.rows[0];
	if (row === undefined) {
		throw new Error("no user");
	}
	await submit(browser, "/admin/profile/forms/two_factor_confirm", {
		code: await currentCode(row),
	});
	return { ...panel, browser, row };
}

/** Moves past the step the last code used, so the next one is not a replay. */
const nextStep = () => setSystemTime(new Date(Date.now() + 31_000));

async function challengeWith(browser: Visit, code: string) {
	return submit(browser, "/admin/two-factor-challenge/forms/challenge", { code });
}

describe("auth: two-factor", () => {
	test("enrolling shows the recovery codes once and keeps the session in", async () => {
		const { browser, row } = await enrolled();
		expect(row.two_factor_confirmed_at).toBeString();
		const first = JSON.stringify(await props(browser, "/admin/profile"));
		expect(first).toContain('"name":"two_factor_manage"');
		expect(first).toMatch(/[A-Za-z0-9]{10}-[A-Za-z0-9]{10}/);
		expect(JSON.stringify(await props(browser, "/admin/profile"))).not.toMatch(
			/[A-Za-z0-9]{10}-[A-Za-z0-9]{10}/,
		);
		expect((await browser("/admin/posts", { inertia: true })).status).toBe(200);
	});

	test("enable on an enabled account keeps the confirmed secret", async () => {
		const { browser, row } = await enrolled();
		const secret = row.two_factor_secret;
		await submit(browser, "/admin/profile/forms/two_factor_enable", {
			current_password: "secret-password",
		});
		expect(row.two_factor_secret).toBe(secret);
		expect(row.two_factor_confirmed_at).toBeString();
	});

	test("a new sign-in is parked until the code passes, then lands where it was going", async () => {
		const { visit, row } = await enrolled();
		const browser = visit();
		await browser("/admin/posts");
		const parked = await signIn(browser);
		expect(parked.headers.get("location")).toBe("/admin/two-factor-challenge");
		expect((await browser("/admin/posts")).headers.get("location")).toBe("/admin/login");
		nextStep();
		const passed = await challengeWith(browser, await currentCode(row));
		expect(passed.headers.get("location")).toBe("/admin/posts");
		expect((await browser("/admin/posts", { inertia: true })).status).toBe(200);
	});

	test("an accepted code cannot be replayed", async () => {
		const { visit, row } = await enrolled();
		nextStep();
		const code = await currentCode(row);
		const first = visit();
		await signIn(first);
		await challengeWith(first, code);
		const second = visit();
		await signIn(second);
		await challengeWith(second, code);
		expect((await props(second, "/admin/two-factor-challenge")).errors).toEqual({
			code: "Invalid code.",
		});
	});

	test("a recovery code works once", async () => {
		const { visit, row, admin } = await enrolled();
		expect(admin.prefix).toBe("/admin");
		const runtime = {
			settings: { config: { secret: "a-test-secret-that-is-long-enough-for-auth!!" } },
		};
		const [code = ""] = await recoveryCodes(runtime as never, row);
		const first = visit();
		await signIn(first);
		expect((await challengeWith(first, code)).headers.get("location")).toBe("/admin");
		const second = visit();
		await signIn(second);
		await challengeWith(second, code);
		expect((await props(second, "/admin/two-factor-challenge")).errors).toEqual({
			code: "Invalid code.",
		});
	});

	test("five wrong codes drop the parked sign-in", async () => {
		const { visit } = await enrolled();
		const browser = visit();
		await signIn(browser);
		for (let i = 0; i < 6; i++) {
			await challengeWith(browser, "000000");
		}
		expect((await browser("/admin/two-factor-challenge")).headers.get("location")).toBe(
			"/admin/login",
		);
	});

	test("turning it off takes a code", async () => {
		const { browser, row } = await enrolled();
		nextStep();
		const wrong = await action(browser, "/admin/profile/actions/disable", {
			form: { code: "123456" },
		});
		expect(wrong.status).toBe(422);
		const res = await action(browser, "/admin/profile/actions/disable", {
			form: { code: await currentCode(row) },
		});
		expect(res.status).toBe(200);
		expect(row.two_factor_confirmed_at).toBeNull();
	});
});
