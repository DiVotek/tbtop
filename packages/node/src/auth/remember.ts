import { readCookie } from "../server/inertia/cookies";
import type { AuthUserRow } from "./config";
import { fromBase64url, hmac, randomString, safeEqual, toBase64url } from "./crypto";

/**
 * Laravel's remember-me cookie: `id|remember_token|password digest`, signed.
 * A new password or a logout (which cycles the token) voids every copy.
 */
export interface RememberCookie {
	name: string;
	/** `appUrl`: behind a TLS proxy the request itself says http. */
	origin?: string;
	path: string;
	secret: string;
	seconds: number;
}

const payload = (row: AuthUserRow, token: string, digest: string) =>
	toBase64url(new TextEncoder().encode(JSON.stringify([row.id, token, digest])));

export async function rememberLine(
	cookie: RememberCookie,
	request: Request,
	value: { row: AuthUserRow; token: string; digest: string },
): Promise<string> {
	const body = payload(value.row, value.token, value.digest);
	const signed = `${body}.${await hmac(cookie.secret, `remember|${body}`)}`;
	return `${cookie.name}=${signed}; ${attributes(cookie, request)}; Max-Age=${cookie.seconds}`;
}

export function forgetLine(cookie: RememberCookie, request: Request): string {
	return `${cookie.name}=; ${attributes(cookie, request)}; Max-Age=0`;
}

function attributes(cookie: RememberCookie, request: Request): string {
	const secure = new URL(cookie.origin ?? request.url).protocol === "https:" ? "; Secure" : "";
	return `Path=${cookie.path}; HttpOnly; SameSite=Lax${secure}`;
}

/** The cookie's `[id, token, digest]`, once its signature checks out. */
export async function readRemember(
	cookie: RememberCookie,
	request: Request,
): Promise<[string | number, string, string] | null> {
	const raw = readCookie(request, cookie.name);
	const [body, signature] = (raw ?? "").split(".");
	if (body === undefined || signature === undefined || body === "") {
		return null;
	}
	if (!safeEqual(signature, await hmac(cookie.secret, `remember|${body}`))) {
		return null;
	}
	const bytes = fromBase64url(body);
	const value: unknown = bytes === null ? null : JSON.parse(new TextDecoder().decode(bytes));
	return Array.isArray(value) && value.length === 3 ? (value as [string, string, string]) : null;
}

export const newRememberToken = (): string => randomString(60);
