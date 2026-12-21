import { validated } from "../server/endpoints/validateWith";
import { invalid } from "../server/http";
import { pull } from "../server/inertia/session";
import type { PageDef } from "../server/page";
import type { AuthUserRow } from "./config";
import { type AuthRuntime, KEYS } from "./runtime";
import { t } from "./strings";

/** What an auth page is to the panel's gates (PHP: its middleware). */
export type AuthRole = "guest" | "challenge" | "verify" | "profile";

const roles = new WeakMap<PageDef, AuthRole>();

export function withRole(page: PageDef, role: AuthRole): PageDef {
	roles.set(page, role);
	return page;
}

export const roleOf = (page: PageDef): AuthRole | undefined => roles.get(page);

/** The throttle's view of the client: the host's `clientIp`, else none. */
export const clientIp = (auth: AuthRuntime, request: Request): string =>
	auth.settings.config.clientIp?.(request) ?? "";

/** A same-site path only: `//evil.example` and absolute URLs never come back out. */
const isLocalPath = (value: unknown): value is string =>
	typeof value === "string" && value.startsWith("/") && !value.startsWith("//");

/** The URL the guest was bounced from (taken out of the session), else the panel root. */
export async function intendedOr(auth: AuthRuntime, request: Request): Promise<string> {
	const intended = await pull(await auth.sessions(request), KEYS.intended);
	return isLocalPath(intended) ? intended : auth.panel.prefix || "/";
}

/** redirect()->guest(): remembers a GET page visit, to resume it after signing in. */
export async function rememberIntended(auth: AuthRuntime, request: Request): Promise<void> {
	if (request.method === "GET") {
		const url = new URL(request.url);
		await (await auth.sessions(request)).set(KEYS.intended, url.pathname + url.search);
	}
}

/** ValidationException::withMessages(). */
export const fail = (field: string, message: string) => invalid({ [field]: [message] });

/** Validator::make()->validate() against the form, in the request's locale. */
export function check(
	form: unknown,
	rules: Record<string, string[]>,
): Promise<Record<string, unknown>> {
	return validated(form, rules, {});
}

/** Throws with `message` under `field` while `key` is out of attempts. */
export async function throttle(
	auth: AuthRuntime,
	{ key, max, field }: { key: string; max: number; field: string },
	message: string,
): Promise<void> {
	if ((await auth.limiter.attempts(key)) >= max) {
		throw fail(
			field,
			message.replaceAll(":seconds", String(await auth.limiter.availableIn(key))),
		);
	}
}

/** Throws under current_password unless it matches; wrong ones are throttled per user, five a minute. */
export async function confirmCurrentPassword(
	auth: AuthRuntime,
	row: AuthUserRow,
	password: unknown,
): Promise<void> {
	const key = `tbtop-profile-password|${row.id}`;
	await throttle(auth, { key, max: 5, field: "current_password" }, t("auth.profile.throttle"));
	if (typeof password !== "string" || password === "") {
		throw fail("current_password", t("auth.profile.current_required"));
	}
	if (!(await auth.settings.config.passwords.verify(password, row.password))) {
		await auth.limiter.hit(key, 60);
		throw fail("current_password", t("auth.profile.wrong_password"));
	}
	await auth.limiter.clear(key);
}

/** The signed-in user; pages behind the panel's auth always have one. */
export async function signedIn(auth: AuthRuntime, request: Request): Promise<AuthUserRow> {
	const row = await auth.row(request);
	if (row === null) {
		throw new Error("This auth page needs a signed-in user.");
	}
	return row;
}

/** Absolute link for a mail: `appUrl`, else the request's own origin. */
export const mailUrl = (auth: AuthRuntime, request: Request, path: string): string =>
	new URL(path, auth.settings.config.appUrl ?? request.url).href;
