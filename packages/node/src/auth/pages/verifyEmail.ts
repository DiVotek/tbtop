import { type ActionCtx, Effects, type S } from "../../dsl";
import { definePage, type PageDef } from "../../server/page";
import type { AuthUserRow } from "../config";
import { hmac, sha1 } from "../crypto";
import { mailUrl, signedIn, withRole } from "../flow";
import type { AuthRuntime } from "../runtime";
import { t } from "../strings";

export interface VerifyCore {
	/** Mails a fresh link, throttled per user. */
	resend(ctx: ActionCtx): Promise<Effects>;
	/** The page is chrome-less, so it carries its own way out. */
	logout(ctx: ActionCtx): Promise<Effects>;
}

type Verify = NonNullable<AuthRuntime["settings"]["verify"]>;

/** MustVerifyEmail::hasVerifiedEmail(), for the users the host says must verify. */
export function needsVerification(auth: AuthRuntime, row: AuthUserRow): boolean {
	const verify = auth.settings.verify;
	if (verify === null || (verify.mustVerify !== undefined && !verify.mustVerify(row))) {
		return false;
	}
	return row.email_verified_at === null || row.email_verified_at === undefined;
}

/** The signed part of a link: path and expiry, origin-free so a proxy cannot break it. */
export const verifySignature = (auth: AuthRuntime, pathAndExpiry: string) =>
	hmac(auth.settings.config.secret, `verify|${pathAndExpiry}`);

/** Mails `row` a signed link to `{path}/{id}/{hash}`, valid for `expire` minutes. */
export async function sendVerificationLink(
	auth: AuthRuntime,
	request: Request,
	row: AuthUserRow,
): Promise<void> {
	const verify = auth.settings.verify;
	if (verify === null) {
		return;
	}
	const expires = Math.floor(Date.now() / 1000) + verify.expire * 60;
	const path = `${auth.url(verify.path)}/${encodeURIComponent(String(row.id))}/${await sha1(row.email)}`;
	const signed = `${path}?expires=${expires}`;
	const url = `${signed}&signature=${await verifySignature(auth, signed)}`;
	await auth.settings.config.mail?.verifyEmail?.(row, mailUrl(auth, request, url));
}

async function resend(auth: AuthRuntime, verify: Verify, ctx: ActionCtx): Promise<Effects> {
	const row = await signedIn(auth, ctx.request);
	if (!needsVerification(auth, row)) {
		return Effects.make().redirect(auth.panel.prefix || "/");
	}
	const key = `tbtop-verify|${row.id}`;
	if ((await auth.limiter.attempts(key)) >= verify.maxAttempts) {
		const seconds = await auth.limiter.availableIn(key);
		return Effects.make().notify(t("auth.verify.throttle", { seconds }), "error");
	}
	await auth.limiter.hit(key, 60);
	await sendVerificationLink(auth, ctx.request, row);
	return Effects.make().notify(t("auth.verify.sent"));
}

async function logout(auth: AuthRuntime, ctx: ActionCtx): Promise<Effects> {
	await auth.signOut(ctx.request);
	return Effects.make().redirect(auth.panel.prefix || "/");
}

async function verifyView(
	s: S,
	{ auth, request, core }: { auth: AuthRuntime; request: Request; core: VerifyCore },
) {
	const row = await signedIn(auth, request);
	if (!needsVerification(auth, row)) {
		return s.stack([
			s.displayText(t("auth.verify.verified")).variant("heading"),
			s.actionsRow([
				s
					.action("continue")
					.label(t("auth.verify.continue"))
					.color("primary")
					.url(auth.panel.prefix || "/"),
			]),
		]);
	}
	const profile = auth.settings.profile;
	return s.stack([
		s.displayText(t("auth.verify.title")).variant("heading"),
		s.displayText(t("auth.verify.prompt", { email: row.email })),
		s.actionsRow([
			s
				.action("send")
				.label(t("auth.verify.send"))
				.color("primary")
				.handle((ctx) => core.resend(ctx)),
			...(profile === null
				? []
				: [
						s
							.action("profile")
							.label(t("auth.profile.title"))
							.url(auth.url(profile.path))
							.link(),
					]),
			s
				.action("logout")
				.label(t("auth.verify.logout"))
				.link()
				.handle((ctx) => core.logout(ctx)),
		]),
	]);
}

/** Where a signed-in user with an unverified email lands while verification is on. */
export function verifyEmailPage(auth: AuthRuntime, verify: Verify): PageDef {
	const core: VerifyCore = {
		resend: (ctx) => resend(auth, verify, ctx),
		logout: (ctx) => logout(auth, ctx),
	};
	const page = definePage({
		path: verify.path,
		title: () => t("auth.verify.title"),
		layout: "center",
		mcp: false,
		view: (s, { request }) => verify.view?.(s, core) ?? verifyView(s, { auth, request, core }),
	});
	return withRole(page, "verify");
}
