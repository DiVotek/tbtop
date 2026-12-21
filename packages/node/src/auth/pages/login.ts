import type { ActionCtx, S } from "../../dsl";
import { definePage, type PageDef } from "../../server/page";
import { check, clientIp, fail, intendedOr, throttle, withRole } from "../flow";
import type { AuthRuntime } from "../runtime";
import { t } from "../strings";
import { isEnabled } from "../twoFactor/codes";
import { TwoFactorSession } from "../twoFactor/session";

export interface LoginCore {
	/** Throttle, password check, sign-in (or the 2FA park): the URL to go to next. */
	authenticate(ctx: ActionCtx): Promise<string>;
}

const dummies = new WeakMap<AuthRuntime, Promise<string>>();

/** A hash to verify against for an unknown email, so both answers take as long. */
function dummyHash(auth: AuthRuntime): Promise<string> {
	const known = dummies.get(auth);
	if (known !== undefined) {
		return known;
	}
	const hash = Promise.resolve(auth.settings.config.passwords.hash("tbtop-no-such-user"));
	dummies.set(auth, hash);
	return hash;
}

/**
 * The security core. Every attempt is counted before the password check is
 * answered, and a success gives the slot back.
 */
async function authenticate(auth: AuthRuntime, ctx: ActionCtx): Promise<string> {
	const form = await check(ctx.form, {
		email: ["required", "string"],
		password: ["required", "string"],
	});
	const email = String(form.email);
	const key = `tbtop-login|${email.toLowerCase()}|${clientIp(auth, ctx.request)}`;
	const { maxAttempts, afterAuthenticated } = auth.settings.login;
	await throttle(auth, { key, max: maxAttempts, field: "email" }, t("auth.login.throttle"));
	const row = await auth.users.findByEmail(email);
	const hash = row?.password ?? (await dummyHash(auth));
	const verified = await auth.settings.config.passwords.verify(String(form.password), hash);
	const passes = row !== null && verified;
	if (row === null || !passes) {
		await auth.limiter.hit(key, 60);
		throw fail("email", t("auth.login.failed"));
	}
	await auth.limiter.clear(key);
	const remember = ctx.form.remember === true;
	const twoFactor = await TwoFactorSession.of(auth, ctx.request);
	// A sign-in parked earlier in this browser must not outlive this one.
	await twoFactor.forgetParked();
	const challenge = auth.settings.twoFactor;
	if (challenge !== null && isEnabled(row)) {
		await twoFactor.park(row, remember);
		return auth.url(challenge.path);
	}
	await auth.signIn(ctx.request, row, remember);
	return (await afterAuthenticated?.(row, ctx)) ?? intendedOr(auth, ctx.request);
}

function loginView(s: S, auth: AuthRuntime, core: LoginCore) {
	const reset = auth.settings.reset;
	return s.stack([
		s.displayText(t("auth.login.title")).variant("heading"),
		s
			.form("login", [
				s.text("email").label(t("auth.login.email")).required().rules("email"),
				s.password("password").label(t("auth.login.password")).required(),
				s.checkbox("remember").label(t("auth.login.remember")),
				s.actionsRow([
					s.action("submit").label(t("auth.login.submit")).color("primary").submit(),
					...(reset === null
						? []
						: [
								s
									.action("forgot")
									.label(t("auth.login.forgot"))
									.url(auth.url(reset.forgotPath))
									.link(),
							]),
				]),
			])
			.guardUnsaved(false)
			.record({ email: "", password: "", remember: false })
			.onSubmit((ctx) => core.authenticate(ctx)),
	]);
}

/** Email + password sign-in (PHP LoginPage). */
export function loginPage(auth: AuthRuntime): PageDef {
	const core: LoginCore = { authenticate: (ctx) => authenticate(auth, ctx) };
	const page = definePage({
		path: auth.settings.login.path,
		title: () => t("auth.login.title"),
		layout: "center",
		public: true,
		mcp: false,
		view: (s) => auth.settings.login.view?.(s, core) ?? loginView(s, auth, core),
	});
	return withRole(page, "guest");
}
