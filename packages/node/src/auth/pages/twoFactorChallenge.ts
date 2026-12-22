import type { ActionCtx, S } from "../../dsl";
import { definePage, type PageDef } from "../../server/page";
import { fail, intendedOr, withRole } from "../flow";
import type { AuthRuntime } from "../runtime";
import { t } from "../strings";
import { isLockedOut, lockoutMessage, verifyCode } from "../twoFactor/codes";
import { TwoFactorSession } from "../twoFactor/session";

export interface ChallengeCore {
	/** Throttle, verify, sign in, mark the session passed: the URL to go to next. */
	challenge(ctx: ActionCtx): Promise<string>;
}

async function challenge(auth: AuthRuntime, ctx: ActionCtx): Promise<string> {
	const session = await TwoFactorSession.of(auth, ctx.request);
	const row = await session.challengedUser(ctx.request);
	if (row === null) {
		throw fail("code", t("auth.two_factor.expired"));
	}
	const passes =
		!(await isLockedOut(auth, row)) &&
		(await verifyCode(auth, row, String(ctx.form.code ?? "")));
	if (!passes) {
		if (!(await isLockedOut(auth, row))) {
			throw fail("code", t("auth.two_factor.invalid"));
		}
		// A lockout drops the parked sign-in: further guesses need the password again.
		await session.forgetParked();
		throw fail("code", await lockoutMessage(auth, row));
	}
	// A parked sign-in is completed here; a user a remember cookie signed in already is.
	if ((await auth.row(ctx.request))?.id !== row.id) {
		await auth.signIn(ctx.request, row, session.remembers());
	}
	await session.forgetParked();
	await session.pass(row);
	const after = await auth.settings.login.afterAuthenticated?.(row, ctx);
	return after ?? intendedOr(auth, ctx.request);
}

function challengeView(s: S, core: ChallengeCore) {
	return s.stack([
		s.displayText(t("auth.two_factor.title")).variant("heading"),
		s.displayText(t("auth.two_factor.prompt")).variant("muted"),
		s
			.form("challenge", [
				// Text, not otp: six digit slots would refuse recovery codes.
				s
					.text("code")
					.label(t("auth.two_factor.code"))
					.required()
					.rules(["string", "max:64"])
					.placeholder(t("auth.two_factor.code_placeholder")),
				s.actionsRow([
					s.action("submit").label(t("auth.two_factor.verify")).color("primary").submit(),
				]),
			])
			.guardUnsaved(false)
			.record({ code: "" })
			.onSubmit((ctx) => core.challenge(ctx)),
	]);
}

/** The second sign-in step: a code from the authenticator app, or a recovery code. */
export function twoFactorChallengePage(auth: AuthRuntime, path: string): PageDef {
	const core: ChallengeCore = { challenge: (ctx) => challenge(auth, ctx) };
	const page = definePage({
		path,
		title: () => t("auth.two_factor.title"),
		layout: "center",
		public: true,
		mcp: false,
		view: (s) => auth.settings.twoFactor?.view?.(s, core) ?? challengeView(s, core),
	});
	return withRole(page, "challenge");
}
