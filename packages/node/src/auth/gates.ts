import { json } from "../server/http";
import { isInertia, redirectTo } from "../server/inertia/protocol";
import type { PageDef } from "../server/page";
import type { AuthUserRow } from "./config";
import { rememberIntended, roleOf } from "./flow";
import { needsVerification } from "./pages/verifyEmail";
import type { AuthRuntime } from "./runtime";
import { t } from "./strings";
import { isEnabled } from "./twoFactor/codes";
import { TwoFactorSession } from "./twoFactor/session";

/** A bounced JSON call answers 403; a page visit goes to `url` (a GET resumes after). */
async function bounce(
	auth: AuthRuntime,
	request: Request,
	to: { url: string; json: boolean; message: string },
) {
	if (to.json && !isInertia(request)) {
		return json({ message: to.message }, 403);
	}
	await rememberIntended(auth, request);
	return redirectTo(to.url);
}

/** RequireTwoFactor, then RequireVerifiedEmail, for a signed-in user on a panel page. */
async function signedInGates(
	auth: AuthRuntime,
	request: Request,
	{ page, row, json }: { page: PageDef; row: AuthUserRow; json: boolean },
): Promise<Response | null> {
	const twoFactor = auth.settings.twoFactor;
	if (
		twoFactor !== null &&
		isEnabled(row) &&
		!(await TwoFactorSession.of(auth, request)).hasPassed(row)
	) {
		const message = t("auth.two_factor.required");
		return bounce(auth, request, { url: auth.url(twoFactor.path), json, message });
	}
	const role = roleOf(page);
	const verify = auth.settings.verify;
	if (
		verify === null ||
		role === "verify" ||
		role === "profile" ||
		!needsVerification(auth, row)
	) {
		return null;
	}
	return bounce(auth, request, {
		url: auth.url(verify.path),
		json,
		message: "Your email address is not verified.",
	});
}

/**
 * The auth pages' middleware: RedirectSignedInUsers on the sign-in screens,
 * EnsureChallengeIsPending on the challenge, the factor and email checks elsewhere.
 */
export async function authGate(
	auth: AuthRuntime,
	request: Request,
	{ page, json }: { page: PageDef; json: boolean },
): Promise<Response | null> {
	const role = roleOf(page);
	const row = await auth.row(request);
	if (role === "guest") {
		return row === null ? null : redirectTo(auth.panel.prefix || "/");
	}
	if (role === "challenge") {
		const owes = await (await TwoFactorSession.of(auth, request)).challengedUser(request);
		return owes === null ? redirectTo(auth.url(auth.settings.login.path)) : null;
	}
	if (page.public === true || row === null) {
		return null;
	}
	return signedInGates(auth, request, { page, row, json });
}
