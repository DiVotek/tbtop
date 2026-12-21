import { trans } from "../../i18n";
import type { AuthUserRow } from "../config";
import { decrypt, encrypt, safeEqual } from "../crypto";
import type { AuthRuntime } from "../runtime";
import { verifyTotp } from "../totp";

/** Failed codes allowed per user per minute. */
const MAX_ATTEMPTS = 5;

const throttleKey = (row: AuthUserRow) => `tbtop-two-factor|${row.id}`;

/** Whether the user finished enrolment; a pending secret alone does not count. */
export const isEnabled = (row: AuthUserRow | null): boolean =>
	row !== null &&
	row.two_factor_confirmed_at !== null &&
	row.two_factor_confirmed_at !== undefined;

export async function secretOf(auth: AuthRuntime, row: AuthUserRow): Promise<string | null> {
	const sealed = row.two_factor_secret;
	return typeof sealed === "string" ? decrypt(auth.settings.config.secret, sealed) : null;
}

/** The unused recovery codes. */
export async function recoveryCodes(auth: AuthRuntime, row: AuthUserRow): Promise<string[]> {
	const sealed = row.two_factor_recovery_codes;
	const plain =
		typeof sealed === "string" ? await decrypt(auth.settings.config.secret, sealed) : null;
	const codes: unknown = plain === null ? [] : JSON.parse(plain);
	return Array.isArray(codes)
		? codes.filter((code): code is string => typeof code === "string")
		: [];
}

export const sealCodes = (auth: AuthRuntime, codes: string[]): Promise<string> =>
	encrypt(auth.settings.config.secret, JSON.stringify(codes));

export async function isLockedOut(auth: AuthRuntime, row: AuthUserRow): Promise<boolean> {
	return (await auth.limiter.attempts(throttleKey(row))) >= MAX_ATTEMPTS;
}

export async function lockoutMessage(auth: AuthRuntime, row: AuthUserRow): Promise<string> {
	return trans("auth.two_factor.throttle", {
		seconds: await auth.limiter.availableIn(throttleKey(row)),
	});
}

/** hit() first and decide on its count, so a parallel burst gets no more than MAX_ATTEMPTS checks. */
async function throttled(
	auth: AuthRuntime,
	row: AuthUserRow,
	check: () => Promise<boolean>,
): Promise<boolean> {
	if ((await auth.limiter.hit(throttleKey(row), 60)) > MAX_ATTEMPTS || !(await check())) {
		return false;
	}
	await auth.limiter.clear(throttleKey(row));
	return true;
}

/** A valid TOTP or an unused recovery code (then consumed). Always false while locked out. */
export function verifyCode(auth: AuthRuntime, row: AuthUserRow, code: string): Promise<boolean> {
	return throttled(
		auth,
		row,
		async () => (await acceptTotp(auth, row, code)) || consumeRecoveryCode(auth, row, code),
	);
}

/** A valid TOTP only, under the same throttle: enrolment has no recovery codes yet. */
export function verifyTotpCode(
	auth: AuthRuntime,
	row: AuthUserRow,
	code: string,
): Promise<boolean> {
	return throttled(auth, row, () => acceptTotp(auth, row, code));
}

/** A TOTP newer than the last accepted one; the step is recorded by a conditional update. */
async function acceptTotp(auth: AuthRuntime, row: AuthUserRow, raw: string): Promise<boolean> {
	const code = raw.replaceAll(" ", "");
	const secret = await secretOf(auth, row);
	if (!/^\d{6}$/.test(code) || secret === null) {
		return false;
	}
	const step = await verifyTotp(secret, code, row.two_factor_last_used_step ?? null);
	if (step === null) {
		return false;
	}
	const column = "two_factor_last_used_step";
	if (!(await auth.users.update(row.id, { [column]: step }, { column, below: step }))) {
		return false;
	}
	row.two_factor_last_used_step = step;
	return true;
}

/** Swaps the list only if it is still the one read, so one code cannot be redeemed twice. */
async function consumeRecoveryCode(
	auth: AuthRuntime,
	row: AuthUserRow,
	raw: string,
): Promise<boolean> {
	const code = raw.trim();
	const codes = await recoveryCodes(auth, row);
	const match = codes.findIndex((stored) => safeEqual(stored, code));
	if (match === -1) {
		return false;
	}
	const remaining = await sealCodes(auth, codes.toSpliced(match, 1));
	const column = "two_factor_recovery_codes";
	const guard = { column, equals: row.two_factor_recovery_codes ?? null };
	if (!(await auth.users.update(row.id, { [column]: remaining }, guard))) {
		return false;
	}
	row.two_factor_recovery_codes = remaining;
	return true;
}
