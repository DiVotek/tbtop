import { SESSION_USER, type SessionStore } from "../server/inertia/session";
import { userFor } from "../server/testing";
import type { AuthUserRow } from "./config";
import { hmac, safeEqual } from "./crypto";
import {
	forgetLine,
	newRememberToken,
	type RememberCookie,
	readRemember,
	rememberLine,
} from "./remember";
import type { AuthSettings } from "./settings";

/** Session keys, as PHP names them where PHP has one. */
export const KEYS = {
	intended: "url.intended",
	pending: "tbtop_two_factor.pending",
	codes: "tbtop_two_factor.recovery_codes",
	digest: (panel: string) => `password_hash_${panel}`,
	passed: (panel: string) => `tbtop_two_factor.passed.${panel}`,
};

const HIDDEN = ["password", "remember_token", "two_factor_secret", "two_factor_recovery_codes"];

export interface PanelRef {
	id: string;
	prefix: string;
	brand?: string;
}

/**
 * The panel's guard: who the session belongs to, signing in and out, the
 * remember cookie. A changed password signs every other session out, as
 * Laravel's AuthenticateSession does.
 */
export class AuthRuntime<U extends AuthUserRow = AuthUserRow> {
	private readonly rows = new WeakMap<Request, Promise<U | null>>();
	private readonly cookies = new WeakMap<Request, string[]>();
	readonly remember: RememberCookie;

	constructor(
		readonly settings: AuthSettings<U>,
		readonly panel: PanelRef,
		readonly sessions: (request: Request) => Promise<SessionStore>,
	) {
		this.remember = {
			name: `remember_${panel.id}`,
			origin: settings.config.appUrl,
			path: this.home(),
			secret: settings.config.secret,
			seconds: settings.rememberSeconds,
		};
	}

	get users() {
		return this.settings.config.users;
	}

	get limiter() {
		return this.settings.limiter;
	}

	url(path: string): string {
		return `${this.panel.prefix}/${path}`;
	}

	/** The panel root, `/` for a panel mounted at the site root. */
	home(): string {
		return this.panel.prefix || "/";
	}

	digest(row: AuthUserRow): Promise<string> {
		return hmac(this.settings.config.secret, `password|${row.password}`);
	}

	present(row: U): unknown {
		if (this.settings.config.present !== undefined) {
			return this.settings.config.present(row);
		}
		return Object.fromEntries(Object.entries(row).filter(([key]) => !HIDDEN.includes(key)));
	}

	/** The signed-in user's row, once per request (a test's actingAs user as is). */
	row(request: Request): Promise<U | null> {
		let row = this.rows.get(request);
		if (row === undefined) {
			row = userFor(request, () => this.load(request)) as Promise<U | null>;
			this.rows.set(request, row);
		}
		return row;
	}

	private async load(request: Request): Promise<U | null> {
		const session = await this.sessions(request);
		const stored = session.get(SESSION_USER) as { id?: U["id"] } | undefined;
		const row = stored?.id === undefined ? null : await this.users.find(stored.id);
		if (
			row !== null &&
			safeEqual(String(session.get(KEYS.digest(this.panel.id)) ?? ""), await this.digest(row))
		) {
			return row;
		}
		if (stored !== undefined) {
			await this.forgetSession(session);
		}
		return this.fromRemember(request, session);
	}

	private async fromRemember(request: Request, session: SessionStore): Promise<U | null> {
		const cookie = await readRemember(this.remember, request);
		const row = cookie === null ? null : await this.users.find(cookie[0]);
		if (row === null || cookie === null) {
			return null;
		}
		const token = row.remember_token ?? "";
		if (
			token === "" ||
			!safeEqual(token, cookie[1]) ||
			!safeEqual(cookie[2], await this.digest(row))
		) {
			return null;
		}
		await this.store(session, row);
		return row;
	}

	private async store(session: SessionStore, row: U): Promise<void> {
		await session.set(KEYS.digest(this.panel.id), await this.digest(row));
		await session.set(SESSION_USER, { id: row.id });
	}

	/** Auth::login(): a new session id, and a remember cookie when asked. */
	async signIn(request: Request, row: U, remember: boolean): Promise<void> {
		await this.store(await this.sessions(request), row);
		this.rows.set(request, Promise.resolve(row));
		if (!remember) {
			return;
		}
		let token = row.remember_token ?? "";
		if (token === "") {
			token = newRememberToken();
			await this.users.update(row.id, { remember_token: token });
		}
		this.queue(
			request,
			await rememberLine(this.remember, request, {
				row,
				token,
				digest: await this.digest(row),
			}),
		);
	}

	/** Re-stores this session's digest after its own password change, so only the others end. */
	async keepSignedIn(request: Request, row: U): Promise<void> {
		await this.store(await this.sessions(request), row);
	}

	/** Auth::logout() + invalidate(): the session's auth keys go, the remember token cycles. */
	async signOut(request: Request): Promise<void> {
		const row = await this.row(request);
		if (row !== null && (row.remember_token ?? "") !== "") {
			await this.users.update(row.id, { remember_token: newRememberToken() });
		}
		await this.forgetSession(await this.sessions(request));
		this.rows.set(request, Promise.resolve(null));
		this.queue(request, forgetLine(this.remember, request));
	}

	private async forgetSession(session: SessionStore): Promise<void> {
		for (const key of [
			KEYS.digest(this.panel.id),
			KEYS.passed(this.panel.id),
			KEYS.pending,
			KEYS.intended,
			KEYS.codes,
		]) {
			await session.forget(key);
		}
		await session.forget(SESSION_USER);
	}

	private queue(request: Request, line: string): void {
		this.cookies.set(request, [...(this.cookies.get(request) ?? []), line]);
	}

	/** The remember cookie lines queued on this request, onto its response. */
	commit(request: Request, response: Response): Response {
		const lines = this.cookies.get(request) ?? [];
		if (lines.length === 0) {
			return response;
		}
		const copy = new Response(response.body, response);
		for (const line of lines) {
			copy.headers.append("set-cookie", line);
		}
		return copy;
	}
}
