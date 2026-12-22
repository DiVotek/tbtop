import { renderSVG } from "uqr";
import { type AuthUserRow, sqlNow } from "../config";
import { encrypt, randomString } from "../crypto";
import type { AuthRuntime } from "../runtime";
import { generateSecret, otpauthUrl } from "../totp";
import { isEnabled, sealCodes, secretOf, verifyTotpCode } from "./codes";

const RECOVERY_CODES = 8;

const CLEARED = {
	two_factor_secret: null,
	two_factor_recovery_codes: null,
	two_factor_confirmed_at: null,
	two_factor_last_used_step: null,
};

async function save(
	auth: AuthRuntime,
	row: AuthUserRow,
	patch: Partial<AuthUserRow>,
): Promise<void> {
	await auth.users.update(row.id, patch);
	Object.assign(row, patch);
}

/** A fresh unconfirmed secret; a factor already on is left alone. A new secret starts a fresh replay marker. */
export async function startEnrollment(auth: AuthRuntime, row: AuthUserRow): Promise<void> {
	if (isEnabled(row)) {
		return;
	}
	const secret = await encrypt(auth.settings.config.secret, generateSecret());
	await save(auth, row, { ...CLEARED, two_factor_secret: secret });
}

/** The unconfirmed secret, or null when enrolment has not started or already finished. */
export function pendingSecret(auth: AuthRuntime, row: AuthUserRow): Promise<string | null> {
	return isEnabled(row) ? Promise.resolve(null) : secretOf(auth, row);
}

/** The authenticator-app QR code as an SVG data URI. */
export function qrCode(auth: AuthRuntime, row: AuthUserRow, secret: string): string {
	const issuer = auth.settings.config.appName ?? auth.panel.brand ?? "Tabletop";
	const drawn = renderSVG(otpauthUrl(issuer, row.email || String(row.id), secret), { border: 1 });
	// 192 px, as PHP's RendererStyle(192): the bare viewBox would fill the card.
	const svg = drawn.replace("<svg ", '<svg width="192" height="192" ');
	return `data:image/svg+xml;base64,${btoa(svg)}`;
}

/** Fortify's shape: two random halves of ten characters. */
const newRecoveryCodes = (): string[] =>
	Array.from({ length: RECOVERY_CODES }, () => `${randomString(10)}-${randomString(10)}`);

/** Turns the factor on when `code` matches the pending secret: the new recovery codes, or null. */
export async function confirmEnrollment(
	auth: AuthRuntime,
	row: AuthUserRow,
	code: string,
): Promise<string[] | null> {
	if ((await pendingSecret(auth, row)) === null || !(await verifyTotpCode(auth, row, code))) {
		return null;
	}
	const codes = newRecoveryCodes();
	await save(auth, row, {
		two_factor_confirmed_at: sqlNow(),
		two_factor_recovery_codes: await sealCodes(auth, codes),
	});
	return codes;
}

export async function regenerateRecoveryCodes(
	auth: AuthRuntime,
	row: AuthUserRow,
): Promise<string[]> {
	const codes = newRecoveryCodes();
	await save(auth, row, { two_factor_recovery_codes: await sealCodes(auth, codes) });
	return codes;
}

/** Drops the secret and the recovery codes, confirmed or still pending. */
export function disableTwoFactor(auth: AuthRuntime, row: AuthUserRow): Promise<void> {
	return save(auth, row, CLEARED);
}
