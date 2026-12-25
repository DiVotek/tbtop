import type { ActionCtx, Node, S } from "../dsl";
import type { RateLimiter } from "./limiter";
import type { LoginCore } from "./pages/login";
import type { PasswordResetCore } from "./pages/passwordReset";
import type { ProfileCore } from "./pages/profile";
import type { ChallengeCore } from "./pages/twoFactorChallenge";
import type { VerifyCore } from "./pages/verifyEmail";

/**
 * A user as the auth pages read and write it: Laravel's `users` columns plus
 * Fortify's two-factor ones, so a Node panel can share a Laravel app's table.
 */
export interface AuthUserRow {
	id: string | number;
	name?: string | null;
	email: string;
	/** The password hash; never leaves the server. */
	password: string;
	remember_token?: string | null;
	email_verified_at?: string | Date | null;
	two_factor_secret?: string | null;
	two_factor_recovery_codes?: string | null;
	two_factor_confirmed_at?: string | Date | null;
	two_factor_last_used_step?: number | null;
	[column: string]: unknown;
}

/** An update that applies only while the row still holds what was read. */
export interface UpdateGuard {
	column: string;
	/** The column still equals this value (null: is null). */
	equals?: unknown;
	/** The column is null or below this number. */
	below?: number;
}

/**
 * The host's users table. `update` returns whether a row changed: with a
 * guard, false means another request got there first.
 */
export interface AuthUserStore<U extends AuthUserRow = AuthUserRow> {
	find(id: U["id"]): U | null | Promise<U | null>;
	findByEmail(email: string): U | null | Promise<U | null>;
	update(
		id: U["id"],
		patch: Partial<AuthUserRow>,
		when?: UpdateGuard,
	): boolean | Promise<boolean>;
}

/** The host's password hashing (bcrypt, argon2): Laravel's Hash facade. */
export interface PasswordHasher {
	hash(plain: string): string | Promise<string>;
	verify(plain: string, hash: string): boolean | Promise<boolean>;
}

/**
 * Sends the auth mails; the URL is the whole link to put in the message.
 * Queue the send rather than await SMTP: a known email then answers as fast as an unknown one.
 */
export interface AuthMail<U extends AuthUserRow = AuthUserRow> {
	resetPassword?(user: U, url: string): void | Promise<void>;
	verifyEmail?(user: U, url: string): void | Promise<void>;
}

/**
 * A page's own `view`, in place of the package's: it gets the page's core
 * (throttle, checks, sign-in) to call from its forms, as PHP's protected methods.
 */
export type AuthView<Core> = (s: S, core: Core) => Node | unknown;

export interface LoginOptions<U extends AuthUserRow = AuthUserRow> {
	path?: string;
	/** Failed attempts allowed per email and IP per minute (default 5). */
	maxAttempts?: number;
	/** Runs once signed in (after the code for a 2FA user); a URL replaces the redirect. */
	afterAuthenticated?(
		user: U,
		ctx: ActionCtx,
	): string | null | undefined | Promise<string | null | undefined>;
	view?: AuthView<LoginCore>;
}

export interface PasswordResetOptions {
	forgotPath?: string;
	resetPath?: string;
	/** Minutes a reset link stays valid (default 60). */
	expire?: number;
	forgotView?: AuthView<PasswordResetCore>;
	resetView?: AuthView<PasswordResetCore>;
}

export interface EmailVerificationOptions<U extends AuthUserRow = AuthUserRow> {
	path?: string;
	/** Link requests allowed per user per minute (default 6). */
	maxAttempts?: number;
	/** Minutes a verification link stays valid (default 60). */
	expire?: number;
	/** MustVerifyEmail: which users must verify (default every user). */
	mustVerify?(user: U): boolean;
	view?: AuthView<VerifyCore>;
}

export interface ProfileOptions {
	path?: string;
	/** Builds the page from the core's sections; append your own after them. */
	view?: AuthView<ProfileCore>;
}

export interface TwoFactorOptions {
	path?: string;
	view?: AuthView<ChallengeCore>;
}

export interface AuthConfig<U extends AuthUserRow = AuthUserRow> {
	users: AuthUserStore<U>;
	passwords: PasswordHasher;
	/** 32+ characters: signs reset and verification links, encrypts 2FA secrets. */
	secret: string;
	mail?: AuthMail<U>;
	/** Default: in-process (one server only). */
	limiter?: RateLimiter;
	/**
	 * The client's address, for the per-IP throttles (Request carries none):
	 * Bun's `server.requestIP(request)?.address`, or a header your proxy sets.
	 * Without it sign-ins are throttled per email only.
	 */
	clientIp?(request: Request): string | null | undefined;
	/** Origin of the links in mails, e.g. `https://example.com`; required with reset or verification. */
	appUrl?: string;
	/** The issuer an authenticator app shows (default the panel's brand). */
	appName?: string;
	/** Laravel rules for a new password (default `min:8`, Password::defaults()). */
	passwordRules?: string[];
	/** What the client and `ctx.user` see of the user; default the row minus secrets. */
	present?(user: U): unknown;
	/** Days a "Remember me" sign-in lasts (default 400, the cookie limit browsers keep). */
	rememberDays?: number;
	login?: LoginOptions<U>;
	/** On by default when `mail.resetPassword` is set. */
	passwordReset?: boolean | PasswordResetOptions;
	/** On by default. */
	profile?: boolean | ProfileOptions;
	/** Off by default: on, unverified users can only reach the verification page and the profile. */
	emailVerification?: boolean | EmailVerificationOptions<U>;
	/** Off by default: TOTP with recovery codes, turned on per user from the profile. */
	twoFactor?: boolean | TwoFactorOptions;
}

/** now() as Laravel writes a timestamp column: `Y-m-d H:i:s`, UTC. */
export const sqlNow = (): string => new Date().toISOString().slice(0, 19).replace("T", " ");

/** time(): the Unix timestamp in whole seconds, as signed links and parked sign-ins count it. */
export const nowSeconds = (): number => Math.floor(Date.now() / 1000);

/** A signed token's `expires` is a whole Unix timestamp that has not passed yet. */
export const unexpired = (expires: number): boolean =>
	Number.isInteger(expires) && expires >= nowSeconds();
