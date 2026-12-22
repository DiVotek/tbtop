/* What counts as a public address for a URL import (SsrfGuard, Go's netguard). */

const V4_DENIED: [number, number][] = [
	[0x00000000, 8],
	[0x0a000000, 8],
	[0x64400000, 10],
	[0x7f000000, 8],
	[0xa9fe0000, 16],
	[0xac100000, 12],
	[0xc0000000, 24],
	[0xc0a80000, 16],
	[0xc6120000, 15],
	[0xe0000000, 4],
	[0xf0000000, 4],
];

function parseV4(text: string): number | null {
	const parts = text.split(".");
	if (parts.length !== 4 || !parts.every((p) => /^\d{1,3}$/.test(p) && Number(p) <= 255)) {
		return null;
	}
	return parts.reduce((acc, p) => acc * 256 + Number(p), 0);
}

const inV4 = (ip: number, [base, bits]: [number, number]) =>
	Math.floor(ip / 2 ** (32 - bits)) === Math.floor(base / 2 ** (32 - bits));

const publicV4 = (ip: number) => !V4_DENIED.some((range) => inV4(ip, range));

/** A trailing dotted IPv4 (`::ffff:1.2.3.4`) as two hex groups; null when it is malformed. */
function v4Tail(body: string): string | null {
	const tail = /(\d+\.\d+\.\d+\.\d+)$/.exec(body)?.[1];
	if (tail === undefined) {
		return body;
	}
	const v4 = parseV4(tail);
	const groups = v4 === null ? null : `${(v4 >>> 16).toString(16)}:${(v4 & 0xffff).toString(16)}`;
	return groups === null ? null : `${body.slice(0, -tail.length)}${groups}`;
}

const groupsOf = (part: string | undefined) =>
	part === undefined || part === "" ? [] : part.split(":");

/** Eight 16-bit groups, or null when not an IPv6 literal. */
function parseV6(text: string): number[] | null {
	const body = v4Tail(text.toLowerCase());
	const halves = body?.split("::") ?? [];
	const [head, rest] = [groupsOf(halves[0]), groupsOf(halves[1])];
	const fill =
		halves.length === 2 ? Array(Math.max(0, 8 - head.length - rest.length)).fill("0") : [];
	const groups = [...head, ...fill, ...rest];
	const valid =
		halves.length <= 2 && groups.length === 8 && groups.every((g) => /^[0-9a-f]{1,4}$/.test(g));
	return valid ? groups.map((g) => Number.parseInt(g, 16)) : null;
}

const zeros = (groups: number[]) => groups.every((x) => x === 0);

/** The IPv4 inside a mapped (::ffff:a.b.c.d) or NAT64 (64:ff9b::a.b.c.d) address. */
function embeddedV4(g: number[]): number | null {
	const mapped = zeros(g.slice(0, 5)) && g[5] === 0xffff;
	const nat64 = g[0] === 0x64 && g[1] === 0xff9b && zeros(g.slice(2, 6));
	return mapped || nat64 ? g.slice(6).reduce((acc, x) => acc * 0x10000 + x, 0) : null;
}

function publicV6(g: number[]): boolean {
	const embedded = embeddedV4(g);
	if (embedded !== null) {
		return publicV4(embedded);
	}
	const a = g[0] ?? 0;
	// ::/96 covers the unspecified address, loopback and IPv4-compatible forms.
	const local = zeros(g.slice(0, 6)) || (a & 0xfe00) === 0xfc00 || (a & 0xffc0) === 0xfe80;
	return !local && a < 0xff00;
}

/** A public unicast IPv4 or IPv6 address; false for anything private, reserved or unparseable. */
export function publicAddress(ip: string): boolean {
	const v4 = parseV4(ip);
	if (v4 !== null) {
		return publicV4(v4);
	}
	const v6 = parseV6(ip.replaceAll(/^\[|\]$/g, ""));
	return v6 !== null && publicV6(v6);
}

/** Whether `host` (a URL hostname) is an IP literal. */
export const isIpLiteral = (host: string) =>
	parseV4(host) !== null || parseV6(host.replaceAll(/^\[|\]$/g, "")) !== null;

/** Refuses up front what is plainly not public: a private literal, localhost and .local names. */
export function publicHost(hostname: string): boolean {
	const host = hostname.toLowerCase().replace(/\.$/, "");
	if (host === "" || host === "localhost" || /\.(localhost|local)$/.test(host)) {
		return false;
	}
	return isIpLiteral(host) ? publicAddress(host) : true;
}
