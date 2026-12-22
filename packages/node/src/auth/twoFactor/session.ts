import type { SessionStore } from "../../server/inertia/session";
import type { AuthUserRow } from "../config";
import { safeEqual } from "../crypto";
import { type AuthRuntime, KEYS } from "../runtime";
import { isEnabled } from "./codes";

/** How long a parked sign-in waits for its code before the password is needed again. */
const PARKED_SECONDS = 600;

interface Parked {
	panel: string;
	id: string | number;
	remember: boolean;
	at: number;
	hash: string;
}

const nowSeconds = () => Math.floor(Date.now() / 1000);

/**
 * What the session knows about the panel's second factor: the sign-in parked
 * between password and code, and which user passed the challenge. The pass
 * names the user, so it never carries over to another account.
 */
export class TwoFactorSession {
	constructor(
		private readonly auth: AuthRuntime,
		private readonly session: SessionStore,
	) {}

	static async of(auth: AuthRuntime, request: Request): Promise<TwoFactorSession> {
		return new TwoFactorSession(auth, await auth.sessions(request));
	}

	/** Holds a password-checked user, not yet signed in, until the challenge passes. */
	async park(row: AuthUserRow, remember: boolean): Promise<void> {
		const parked: Parked = {
			panel: this.auth.panel.id,
			id: row.id,
			remember,
			at: nowSeconds(),
			hash: await this.auth.digest(row),
		};
		await this.session.set(KEYS.pending, parked);
	}

	/** The parked user, under ten minutes old and with an unchanged password (a reset ends it). */
	async parkedUser(): Promise<AuthUserRow | null> {
		const parked = this.session.get(KEYS.pending) as Parked | undefined;
		if (parked?.panel !== this.auth.panel.id || nowSeconds() - parked.at > PARKED_SECONDS) {
			return null;
		}
		const row = await this.auth.users.find(parked.id);
		return row !== null && safeEqual(parked.hash, await this.auth.digest(row)) ? row : null;
	}

	/** Who owes a code: the parked user, else a signed-in user with a factor who has not passed it. */
	async challengedUser(request: Request): Promise<AuthUserRow | null> {
		const row = (await this.parkedUser()) ?? (await this.auth.row(request));
		return row !== null && isEnabled(row) && !this.hasPassed(row) ? row : null;
	}

	remembers(): boolean {
		return (this.session.get(KEYS.pending) as Parked | undefined)?.remember === true;
	}

	async forgetParked(): Promise<void> {
		await this.session.forget(KEYS.pending);
	}

	async pass(row: AuthUserRow): Promise<void> {
		await this.session.set(KEYS.passed(this.auth.panel.id), `user|${row.id}`);
	}

	hasPassed(row: AuthUserRow): boolean {
		return this.session.get(KEYS.passed(this.auth.panel.id)) === `user|${row.id}`;
	}
}
