/**
 * The auth pages' crypto on Web Crypto only, so they run on Bun, Node and
 * Workers alike: HMAC signatures, AES-GCM for stored secrets, random codes.
 */
const encoder = new TextEncoder();

export function toBase64url(bytes: Uint8Array): string {
	let binary = "";
	for (const byte of bytes) {
		binary += String.fromCodePoint(byte);
	}
	return btoa(binary).replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/, "");
}

export function fromBase64url(text: string): Uint8Array<ArrayBuffer> | null {
	try {
		const binary = atob(text.replaceAll("-", "+").replaceAll("_", "/"));
		return Uint8Array.from(binary, (char) => char.codePointAt(0) ?? 0);
	} catch {
		return null;
	}
}

const hex = (buffer: ArrayBuffer): string =>
	[...new Uint8Array(buffer)].map((byte) => byte.toString(16).padStart(2, "0")).join("");

const hmacKeys = new Map<string, Promise<CryptoKey>>();

function hmacKey(secret: string): Promise<CryptoKey> {
	let key = hmacKeys.get(secret);
	if (key === undefined) {
		key = crypto.subtle.importKey(
			"raw",
			encoder.encode(secret),
			{ name: "HMAC", hash: "SHA-256" },
			false,
			["sign"],
		);
		hmacKeys.set(secret, key);
	}
	return key;
}

/** HMAC-SHA256 of `data` under `secret`, as hex. */
export async function hmac(secret: string, data: string): Promise<string> {
	return hex(await crypto.subtle.sign("HMAC", await hmacKey(secret), encoder.encode(data)));
}

/** sha1() as PHP prints it: the email hash in a verification link. */
export async function sha1(data: string): Promise<string> {
	return hex(await crypto.subtle.digest("SHA-1", encoder.encode(data)));
}

/** hash_equals(): compares every byte, whatever the first difference. */
export function safeEqual(a: string, b: string): boolean {
	const left = encoder.encode(a);
	const right = encoder.encode(b);
	if (left.length !== right.length) {
		return false;
	}
	let diff = 0;
	for (const [i, byte] of left.entries()) {
		diff |= byte ^ (right[i] ?? 0);
	}
	return diff === 0;
}

const ALPHANUMERIC = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

/** Str::random(): letters and digits from the CSPRNG, without modulo bias. */
export function randomString(length: number): string {
	let out = "";
	while (out.length < length) {
		const fair = [...crypto.getRandomValues(new Uint8Array(length))].filter(
			(byte) => byte < 248,
		);
		out += fair.map((byte) => ALPHANUMERIC[byte % 62]).join("");
	}
	return out.slice(0, length);
}

const aesKeys = new Map<string, Promise<CryptoKey>>();

function aesKey(secret: string): Promise<CryptoKey> {
	let key = aesKeys.get(secret);
	if (key === undefined) {
		key = crypto.subtle
			.digest("SHA-256", encoder.encode(`tbtop-auth|${secret}`))
			.then((digest) =>
				crypto.subtle.importKey("raw", digest, "AES-GCM", false, ["encrypt", "decrypt"]),
			);
		aesKeys.set(secret, key);
	}
	return key;
}

/** encrypt(): AES-GCM with a fresh IV, `iv.ciphertext` in base64url. */
export async function encrypt(secret: string, plain: string): Promise<string> {
	const iv = crypto.getRandomValues(new Uint8Array(12));
	const sealed = await crypto.subtle.encrypt(
		{ name: "AES-GCM", iv },
		await aesKey(secret),
		encoder.encode(plain),
	);
	return `${toBase64url(iv)}.${toBase64url(new Uint8Array(sealed))}`;
}

/** decrypt(): null for anything not sealed under `secret`. */
export async function decrypt(secret: string, sealed: string): Promise<string | null> {
	const [iv, body] = sealed.split(".").map(fromBase64url);
	if (iv === null || iv === undefined || body === null || body === undefined) {
		return null;
	}
	try {
		const plain = await crypto.subtle.decrypt(
			{ name: "AES-GCM", iv },
			await aesKey(secret),
			body,
		);
		return new TextDecoder().decode(plain);
	} catch {
		return null;
	}
}
