import { type ActionCtx, Effects, type S } from "../../dsl";
import { definePage, type PageDef } from "../../server/page";
import type { AuthUserRow } from "../config";
import { hmac, safeEqual } from "../crypto";
import { check, clientIp, fail, mailUrl, throttle, withRole } from "../flow";
import { newRememberToken } from "../remember";
import type { AuthRuntime } from "../runtime";
import { t } from "../strings";

export interface PasswordResetCore {
	sendLink(ctx: ActionCtx): Promise<Effects>;
	resetPassword(ctx: ActionCtx): Promise<Effects>;
}

type Reset = NonNullable<AuthRuntime["settings"]["reset"]>;

/**
 * A reset token is signed, not stored: `expires.hmac(id, email, password hash)`.
 * Setting the new password changes the hash, so a token works once.
 */
async function tokenFor(auth: AuthRuntime, row: AuthUserRow, expires: number): Promise<string> {
	const signed = await hmac(
		auth.settings.config.secret,
		`reset|${row.id}|${row.email}|${row.password}|${expires}`,
	);
	return `${expires}.${signed}`;
}

async function tokenMatches(auth: AuthRuntime, row: AuthUserRow, token: string): Promise<boolean> {
	const expires = Number(token.split(".")[0]);
	if (!Number.isInteger(expires) || expires < Math.floor(Date.now() / 1000)) {
		return false;
	}
	return safeEqual(token, await tokenFor(auth, row, expires));
}

/** Per IP; without `clientIp`, per email, so no one bucket blocks resets for everyone. */
function throttleScope(auth: AuthRuntime, request: Request, email: unknown): string {
	const ip = clientIp(auth, request);
	return ip === "" ? `email:${String(email).toLowerCase()}` : ip;
}

/**
 * Every outcome but the per-IP throttle answers the same, or the form would
 * tell which accounts exist. A user gets at most one mail a minute.
 */
async function sendLink(auth: AuthRuntime, reset: Reset, ctx: ActionCtx): Promise<Effects> {
	const form = await check(ctx.form, { email: ["required", "string"] });
	const key = `tbtop-forgot|${throttleScope(auth, ctx.request, form.email)}`;
	await throttle(auth, { key, max: 5, field: "email" }, t("auth.forgot.throttle"));
	await auth.limiter.hit(key, 60);
	const row = await auth.users.findByEmail(String(form.email));
	const perUser = row === null ? "" : `tbtop-forgot-user|${row.id}`;
	if (row !== null && (await auth.limiter.hit(perUser, 60)) === 1) {
		const token = await tokenFor(auth, row, Math.floor(Date.now() / 1000) + reset.expire * 60);
		const query = new URLSearchParams({ email: row.email });
		const path = `${auth.url(reset.resetPath)}/${encodeURIComponent(token)}?${query.toString()}`;
		await auth.settings.config.mail?.resetPassword?.(row, mailUrl(auth, path));
	}
	return Effects.make().notify(t("auth.forgot.sent")).resetForm();
}

/** An unknown email answers like a bad token; failures are throttled per IP, five a minute. */
async function resetPassword(auth: AuthRuntime, ctx: ActionCtx): Promise<Effects> {
	const rules = ["required", "string", "confirmed", ...auth.settings.passwordRules];
	const form = await check(ctx.form, { email: ["required", "string"], password: rules });
	const key = `tbtop-reset|${throttleScope(auth, ctx.request, form.email)}`;
	await throttle(auth, { key, max: 5, field: "email" }, t("auth.reset.throttle"));
	const row = await auth.users.findByEmail(String(form.email));
	if (row === null || !(await tokenMatches(auth, row, ctx.params.token ?? ""))) {
		await auth.limiter.hit(key, 60);
		throw fail("email", t("auth.reset.invalid"));
	}
	const password = await auth.settings.config.passwords.hash(String(form.password));
	// A new remember_token signs out other devices that kept a remember cookie.
	const patch = { password, remember_token: newRememberToken() };
	// Guarded on the old hash: two requests racing on one token cannot both redeem it.
	if (!(await auth.users.update(row.id, patch, { column: "password", equals: row.password }))) {
		throw fail("email", t("auth.reset.invalid"));
	}
	return Effects.make().notify(t("auth.reset.done")).redirect(auth.url(auth.settings.login.path));
}

function forgotView(s: S, auth: AuthRuntime, core: PasswordResetCore) {
	return s.stack([
		s.displayText(t("auth.forgot.title")).variant("heading"),
		s
			.form("forgot", [
				s.text("email").label(t("auth.login.email")).required().rules("email"),
				s.actionsRow([
					s.action("submit").label(t("auth.forgot.submit")).color("primary").submit(),
					s
						.action("back")
						.label(t("auth.forgot.back"))
						.url(auth.url(auth.settings.login.path))
						.link(),
				]),
			])
			.guardUnsaved(false)
			.record({ email: "" })
			.onSubmit((ctx) => core.sendLink(ctx)),
	]);
}

function resetView(s: S, request: Request, core: PasswordResetCore) {
	return s.stack([
		s.displayText(t("auth.reset.title")).variant("heading"),
		s
			.form("reset", [
				s.text("email").label(t("auth.login.email")).required().rules("email"),
				s.password("password").label(t("auth.reset.password")).required(),
				s.password("password_confirmation").label(t("auth.reset.confirm")).required(),
				s.actionsRow([
					s.action("submit").label(t("auth.reset.submit")).color("primary").submit(),
				]),
			])
			.guardUnsaved(false)
			.record({
				email: new URL(request.url).searchParams.get("email") ?? "",
				password: "",
				password_confirmation: "",
			})
			.onSubmit((ctx) => core.resetPassword(ctx)),
	]);
}

/** ForgotPasswordPage + ResetPasswordPage: the link mail, then the new password. */
export function passwordResetPages(auth: AuthRuntime, reset: Reset): PageDef[] {
	const core: PasswordResetCore = {
		sendLink: (ctx) => sendLink(auth, reset, ctx),
		resetPassword: (ctx) => resetPassword(auth, ctx),
	};
	const shared = { layout: "center", public: true, mcp: false } as const;
	const forgot = definePage({
		...shared,
		path: reset.forgotPath,
		title: () => t("auth.forgot.title"),
		view: (s) => reset.forgotView?.(s, core) ?? forgotView(s, auth, core),
	});
	const resetPage = definePage({
		...shared,
		path: `${reset.resetPath}/$token`,
		title: () => t("auth.reset.title"),
		view: (s, { request }) => reset.resetView?.(s, core) ?? resetView(s, request, core),
	});
	return [withRole(forgot, "guest"), withRole(resetPage, "guest")];
}
