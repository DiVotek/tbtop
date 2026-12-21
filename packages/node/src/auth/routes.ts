import { Effects, materialize } from "../dsl";
import { asJson, json } from "../server/http";
import { redirectTo } from "../server/inertia/protocol";
import { type AuthUserRow, sqlNow } from "./config";
import { safeEqual, sha1 } from "./crypto";
import { intendedOr, rememberIntended } from "./flow";
import { needsVerification, verifySignature } from "./pages/verifyEmail";
import type { AuthRuntime } from "./runtime";
import { t } from "./strings";
import { isEnabled } from "./twoFactor/codes";
import { TwoFactorSession } from "./twoFactor/session";

const forbidden = (message = t("auth.unauthorized")) => json({ message }, 403);

async function signatureValid(auth: AuthRuntime, url: URL): Promise<boolean> {
	const expires = Number(url.searchParams.get("expires"));
	const signature = url.searchParams.get("signature") ?? "";
	if (!Number.isInteger(expires) || expires < Math.floor(Date.now() / 1000)) {
		return false;
	}
	return safeEqual(signature, await verifySignature(auth, `${url.pathname}?expires=${expires}`));
}

/** A guest signs in, a user who owes a code passes it, then the link resumes. */
async function signInFirst(
	auth: AuthRuntime,
	request: Request,
	row: AuthUserRow | null,
): Promise<Response | null> {
	const twoFactor = auth.settings.twoFactor;
	let to: string | null = null;
	if (row === null) {
		to = auth.url(auth.settings.login.path);
	} else if (
		twoFactor !== null &&
		isEnabled(row) &&
		!(await TwoFactorSession.of(auth, request)).hasPassed(row)
	) {
		to = auth.url(twoFactor.path);
	}
	if (to === null) {
		return null;
	}
	await rememberIntended(auth, request);
	return redirectTo(to);
}

/**
 * GET {verify path}/{id}/{hash}, the link in the mail (VerifyEmailController).
 * Checked against the signed-in user, never used to sign anyone in.
 */
async function verifyLink(
	auth: AuthRuntime,
	request: Request,
	[id, hash]: string[],
): Promise<Response> {
	if (!(await signatureValid(auth, new URL(request.url)))) {
		return forbidden(t("auth.verify.invalid_signature"));
	}
	const row = await auth.row(request);
	const away = await signInFirst(auth, request, row);
	if (away !== null || row === null) {
		return away ?? redirectTo(auth.url(auth.settings.login.path));
	}
	if (!safeEqual(String(row.id), id ?? "") || !safeEqual(await sha1(row.email), hash ?? "")) {
		return forbidden();
	}
	if (needsVerification(auth, row)) {
		await auth.users.update(row.id, { email_verified_at: sqlNow() });
	}
	const effects = asJson(await materialize(Effects.make().notify(t("auth.verify.verified"))));
	await (await auth.sessions(request)).set("flash", { "tbtop.effects": effects });
	return redirectTo(await intendedOr(auth, request));
}

/** The auth routes that are not pages; null for any other path. */
export function authRoute(
	auth: AuthRuntime,
	request: Request,
	path: string,
): Promise<Response> | null {
	const verify = auth.settings.verify;
	if (verify === null || request.method !== "GET" || !path.startsWith(`${verify.path}/`)) {
		return null;
	}
	const rest = path.slice(verify.path.length + 1).split("/");
	return rest.length === 2 ? verifyLink(auth, request, rest.map(decodeURIComponent)) : null;
}
