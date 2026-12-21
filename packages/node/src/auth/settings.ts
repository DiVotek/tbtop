import type {
	AuthConfig,
	AuthUserRow,
	EmailVerificationOptions,
	LoginOptions,
	PasswordResetOptions,
	ProfileOptions,
	TwoFactorOptions,
} from "./config";
import { memoryRateLimiter, type RateLimiter } from "./limiter";

/** The auth config with every default filled in; a feature that is off is null. */
export interface AuthSettings<U extends AuthUserRow = AuthUserRow> {
	config: AuthConfig<U>;
	limiter: RateLimiter;
	passwordRules: string[];
	rememberSeconds: number;
	login: LoginOptions<U> & { path: string; maxAttempts: number };
	reset:
		| (PasswordResetOptions & { forgotPath: string; resetPath: string; expire: number })
		| null;
	profile: (ProfileOptions & { path: string }) | null;
	verify:
		| (EmailVerificationOptions<U> & { path: string; maxAttempts: number; expire: number })
		| null;
	twoFactor: (TwoFactorOptions & { path: string }) | null;
}

const optionsOf = <T extends object>(
	value: boolean | T | undefined,
	fallback: boolean,
): T | null => {
	if (value === undefined) {
		return fallback ? ({} as T) : null;
	}
	if (value === false) {
		return null;
	}
	return value === true ? ({} as T) : value;
};

function assertConfig<U extends AuthUserRow>(
	config: AuthConfig<U>,
	settings: AuthSettings<U>,
): void {
	if (config.secret.length < 32) {
		throw new Error("auth.secret needs at least 32 characters.");
	}
	if (settings.reset !== null && config.mail?.resetPassword === undefined) {
		throw new Error("auth.passwordReset needs mail.resetPassword to send the link.");
	}
	if (settings.verify !== null && config.mail?.verifyEmail === undefined) {
		throw new Error("auth.emailVerification needs mail.verifyEmail to send the link.");
	}
	assertAppUrl(config, settings);
}

/** A Host header must never pick the origin of a link in a mail. */
function assertAppUrl<U extends AuthUserRow>(config: AuthConfig<U>, settings: AuthSettings<U>) {
	if ((settings.reset !== null || settings.verify !== null) && config.appUrl === undefined) {
		throw new Error("auth.appUrl is required when the auth pages send mail links.");
	}
}

const resetSettings = (reset: PasswordResetOptions | null) =>
	reset === null
		? null
		: {
				...reset,
				forgotPath: reset.forgotPath ?? "forgot-password",
				resetPath: reset.resetPath ?? "reset-password",
				expire: reset.expire ?? 60,
			};

function verifySettings<U extends AuthUserRow>(verify: EmailVerificationOptions<U> | null) {
	if (verify === null) {
		return null;
	}
	return {
		...verify,
		path: verify.path ?? "verify-email",
		maxAttempts: verify.maxAttempts ?? 6,
		expire: verify.expire ?? 60,
	};
}

const withPath = <T extends { path?: string }>(options: T | null, path: string) =>
	options === null ? null : { ...options, path: options.path ?? path };

export function authSettings<U extends AuthUserRow>(config: AuthConfig<U>): AuthSettings<U> {
	const login = config.login ?? {};
	const settings: AuthSettings<U> = {
		config,
		limiter: config.limiter ?? memoryRateLimiter(),
		passwordRules: config.passwordRules ?? ["min:8"],
		rememberSeconds: (config.rememberDays ?? 400) * 86_400,
		login: { ...login, path: login.path ?? "login", maxAttempts: login.maxAttempts ?? 5 },
		reset: resetSettings(
			optionsOf(config.passwordReset, config.mail?.resetPassword !== undefined),
		),
		profile: withPath(optionsOf<ProfileOptions>(config.profile, true), "profile"),
		verify: verifySettings(optionsOf(config.emailVerification, false)),
		twoFactor: withPath(
			optionsOf<TwoFactorOptions>(config.twoFactor, false),
			"two-factor-challenge",
		),
	};
	assertConfig(config, settings);
	return settings;
}
