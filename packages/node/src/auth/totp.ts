/**
 * RFC 6238 TOTP as Google2FA does it: SHA-1, six digits, 30-second steps,
 * one step of drift either way, base32 secrets.
 */
const ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const PERIOD = 30;
const WINDOW = 1;

export function base32Encode(bytes: Uint8Array): string {
	let bits = 0;
	let value = 0;
	let out = "";
	for (const byte of bytes) {
		value = (value << 8) | byte;
		bits += 8;
		while (bits >= 5) {
			out += ALPHABET[(value >>> (bits - 5)) & 31];
			bits -= 5;
		}
	}
	return bits > 0 ? out + ALPHABET[(value << (5 - bits)) & 31] : out;
}

export function base32Decode(text: string): Uint8Array<ArrayBuffer> | null {
	let bits = 0;
	let value = 0;
	const out: number[] = [];
	for (const char of text.toUpperCase().replaceAll(/[\s=]/g, "")) {
		const index = ALPHABET.indexOf(char);
		if (index === -1) {
			return null;
		}
		value = (value << 5) | index;
		bits += 5;
		if (bits >= 8) {
			out.push((value >>> (bits - 8)) & 255);
			bits -= 8;
		}
	}
	return new Uint8Array(out);
}

/** A fresh 160-bit secret, base32 (32 characters). */
export function generateSecret(): string {
	return base32Encode(crypto.getRandomValues(new Uint8Array(20)));
}

export const currentStep = (now = Date.now()): number => Math.floor(now / 1000 / PERIOD);

/** The six-digit code of `step` for a base32 secret. */
export async function totpCode(secret: string, step: number): Promise<string | null> {
	const key = base32Decode(secret);
	if (key === null || key.length === 0) {
		return null;
	}
	const counter = new DataView(new ArrayBuffer(8));
	counter.setBigUint64(0, BigInt(step));
	const imported = await crypto.subtle.importKey(
		"raw",
		key,
		{ name: "HMAC", hash: "SHA-1" },
		false,
		["sign"],
	);
	const mac = new Uint8Array(await crypto.subtle.sign("HMAC", imported, counter.buffer));
	const offset = (mac.at(-1) ?? 0) & 15;
	const binary = new DataView(mac.buffer).getUint32(offset) & 0x7f_ff_ff_ff;
	return String(binary % 1_000_000).padStart(6, "0");
}

/**
 * verifyKeyNewer(): the step `code` belongs to, within the drift window and
 * after `lastStep`, so an accepted code cannot be replayed. Null otherwise.
 */
export async function verifyTotp(
	secret: string,
	code: string,
	lastStep: number | null,
): Promise<number | null> {
	const now = currentStep();
	for (let step = now - WINDOW; step <= now + WINDOW; step++) {
		if (lastStep !== null && step <= lastStep) {
			continue;
		}
		if ((await totpCode(secret, step)) === code) {
			return step;
		}
	}
	return null;
}

/** The otpauth:// URL an authenticator app scans (Google2FA::getQRCodeUrl). */
export function otpauthUrl(issuer: string, account: string, secret: string): string {
	const label = encodeURIComponent(`${issuer}:${account}`);
	const query = new URLSearchParams({
		secret,
		issuer,
		algorithm: "SHA1",
		digits: "6",
		period: "30",
	});
	return `otpauth://totp/${label}?${query.toString()}`;
}
