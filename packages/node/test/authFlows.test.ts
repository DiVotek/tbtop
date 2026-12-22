import { describe, expect, test } from "bun:test";
import { action, authPanel, hasher, props, signIn, submit } from "./support/auth";

const pathOf = (url: string) => {
	const parsed = new URL(url);
	return parsed.pathname + parsed.search;
};

describe("auth: password reset", () => {
	test("the mailed link sets a new password once; other sessions end", async () => {
		const { visit, mailbox, users } = await authPanel();
		const other = visit();
		await signIn(other);
		const browser = visit();
		await submit(browser, "/admin/forgot-password/forms/forgot", { email: "max@x.dev" });
		const link = mailbox.resets[0]?.url ?? "";
		expect(link).toStartWith("http://x/admin/reset-password/");
		const page = pathOf(link);
		expect(JSON.stringify(await props(browser, page))).toContain('"email":"max@x.dev"');
		const form = page.replace(/\?.*$/, "/forms/reset");
		const body = {
			email: "max@x.dev",
			password: "new-password-1",
			password_confirmation: "new-password-1",
		};
		const done = await submit(browser, form, body);
		expect(done.status).toBe(303);
		expect(await hasher.verify("new-password-1", users.rows[0]?.password ?? "")).toBe(true);
		await submit(browser, form, {
			...body,
			password: "again-pass-2",
			password_confirmation: "again-pass-2",
		});
		expect((await props(browser, page)).errors).toEqual({
			email: "This password reset token is invalid.",
		});
		expect((await other("/admin/posts")).status).toBe(303);
	});

	test("an unknown email answers like a known one and mails nothing", async () => {
		const { visit, mailbox } = await authPanel();
		const browser = visit();
		await submit(browser, "/admin/forgot-password/forms/forgot", { email: "nobody@x.dev" });
		expect(mailbox.resets).toHaveLength(0);
		expect(JSON.stringify(await props(browser, "/admin/forgot-password"))).toContain(
			"reset link",
		);
	});

	test("two requests racing on one token redeem it once", async () => {
		const { visit, mailbox } = await authPanel();
		const browser = visit();
		await submit(browser, "/admin/forgot-password/forms/forgot", { email: "max@x.dev" });
		const page = pathOf(mailbox.resets[0]?.url ?? "");
		const form = page.replace(/\?.*$/, "/forms/reset");
		const body = (password: string) => ({
			email: "max@x.dev",
			password,
			password_confirmation: password,
		});
		const racers = [visit(), visit()];
		await Promise.all(racers.map((racer, i) => submit(racer, form, body(`racer-pass-${i}`))));
		const errors = await Promise.all(
			racers.map(async (racer) => (await props(racer, page)).errors),
		);
		expect(errors.filter((bag) => JSON.stringify(bag).includes("invalid"))).toHaveLength(1);
	});

	test("mail links use appUrl, never the request's Host", async () => {
		const { visit, mailbox } = await authPanel({ appUrl: "https://admin.example" });
		await submit(visit(), "/admin/forgot-password/forms/forgot", { email: "max@x.dev" });
		expect(mailbox.resets[0]?.url ?? "").toStartWith(
			"https://admin.example/admin/reset-password/",
		);
		await expect(authPanel({ appUrl: undefined })).rejects.toThrow("auth.appUrl is required");
	});

	test("one mail a minute per user", async () => {
		const { visit, mailbox } = await authPanel();
		const browser = visit();
		await submit(browser, "/admin/forgot-password/forms/forgot", { email: "max@x.dev" });
		await submit(browser, "/admin/forgot-password/forms/forgot", { email: "max@x.dev" });
		expect(mailbox.resets).toHaveLength(1);
	});
});

describe("auth: email verification", () => {
	test("an unverified user lands on the notice until the signed link verifies them", async () => {
		const { visit, mailbox, users } = await authPanel(
			{ emailVerification: true },
			{ email_verified_at: null },
		);
		const browser = visit();
		await signIn(browser);
		expect((await browser("/admin/posts")).headers.get("location")).toBe("/admin/verify-email");
		expect((await browser("/admin/profile", { inertia: true })).status).toBe(200);
		const sent = await action(browser, "/admin/verify-email/actions/send", {});
		expect(sent.status).toBe(200);
		const link = pathOf(mailbox.verifications[0]?.url ?? "");
		expect((await browser(link.replace("signature=", "signature=0"))).status).toBe(403);
		const verified = await browser(link);
		expect(verified.headers.get("location")).toBe("/admin/posts");
		expect(users.rows[0]?.email_verified_at).toBeString();
		expect((await browser("/admin/posts", { inertia: true })).status).toBe(200);
	});

	test("a malformed verification link answers 400, not a crash", async () => {
		const { visit } = await authPanel({ emailVerification: true }, { email_verified_at: null });
		const browser = visit();
		await signIn(browser);
		expect((await browser("/admin/verify-email/%E0%A4%A/x")).status).toBe(400);
	});

	test("JSON endpoints answer 403 while unverified", async () => {
		const { visit } = await authPanel({ emailVerification: true }, { email_verified_at: null });
		const browser = visit();
		await signIn(browser);
		const res = await browser("/admin/posts/actions/x", { method: "POST", body: "{}" });
		expect(res.status).toBe(403);
	});
});

describe("auth: profile", () => {
	test("the name saves alone; a new email needs the current password", async () => {
		const { visit, users } = await authPanel();
		const browser = visit();
		await signIn(browser);
		await submit(browser, "/admin/profile/forms/profile", {
			name: "Maxim",
			email: "max@x.dev",
		});
		expect(users.rows[0]?.name).toBe("Maxim");
		await submit(browser, "/admin/profile/forms/profile", {
			name: "Maxim",
			email: "new@x.dev",
		});
		expect((await props(browser, "/admin/profile")).errors).toEqual({
			current_password: "The current password field is required.",
		});
		const body = { name: "Maxim", email: "new@x.dev", current_password: "secret-password" };
		await submit(browser, "/admin/profile/forms/profile", body);
		expect(users.rows[0]?.email).toBe("new@x.dev");
	});

	test("a taken email is only revealed after the current password", async () => {
		const { visit, users } = await authPanel();
		users.rows.push({ id: 2, name: "Ann", email: "ann@x.dev", password: "x" });
		const browser = visit();
		await signIn(browser);
		const body = { name: "Max", email: "ann@x.dev" };
		await submit(browser, "/admin/profile/forms/profile", body);
		expect(Object.keys((await props(browser, "/admin/profile")).errors as object)).toEqual([
			"current_password",
		]);
		await submit(browser, "/admin/profile/forms/profile", {
			...body,
			current_password: "secret-password",
		});
		expect((await props(browser, "/admin/profile")).errors).toEqual({
			email: "The email has already been taken.",
		});
	});

	test("a password change keeps this session and ends the others", async () => {
		const { visit, users } = await authPanel();
		const other = visit();
		await signIn(other);
		const browser = visit();
		await signIn(browser);
		const body = {
			current_password: "secret-password",
			password: "brand-new-pass",
			password_confirmation: "brand-new-pass",
		};
		await submit(browser, "/admin/profile/forms/password", body);
		expect(await hasher.verify("brand-new-pass", users.rows[0]?.password ?? "")).toBe(true);
		expect((await browser("/admin/posts", { inertia: true })).status).toBe(200);
		expect((await other("/admin/posts")).status).toBe(303);
	});
});
