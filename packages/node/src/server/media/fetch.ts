import { publicAddress } from "./addresses";

/** A lookup that resolved to a private or reserved address: the import is refused as blocked_url. */
export class NonPublicAddressError extends Error {
	readonly code = "ENONPUBLIC";
	constructor(host: string) {
		super(`Refusing ${host}: it resolves to a non-public address.`);
	}
}

type LookupAddress = { address: string; family: number };
type LookupCallback = (
	error: Error | null,
	address?: string | LookupAddress[],
	family?: number,
) => void;

interface NodeHttp {
	request(
		url: URL,
		options: Record<string, unknown>,
		onResponse: (res: NodeResponse) => void,
	): { on(event: "error", listener: (error: Error) => void): void; end(): void };
}

interface NodeResponse extends AsyncIterable<Uint8Array> {
	statusCode?: number;
	headers: Record<string, string | string[] | undefined>;
	destroy(): void;
}

/**
 * The default URL-import fetch: on Bun and Node a request whose DNS lookup
 * refuses non-public addresses at connect time (so a rebind cannot slip past
 * a pre-check); elsewhere (Workers) the platform's fetch. Never follows a redirect.
 */
export async function publicFetch(url: string, init: { signal: AbortSignal }): Promise<Response> {
	const target = new URL(url);
	const node = await nodeHttp(target.protocol);
	if (node === null) {
		return fetch(target, { redirect: "manual", signal: init.signal });
	}
	const lookup = await guardedLookup();
	return new Promise((resolve, reject) => {
		const options = { lookup, signal: init.signal, agent: false };
		const request = node.request(target, options, (res) => resolve(toResponse(res)));
		request.on("error", reject);
		request.end();
	});
}

async function nodeHttp(protocol: string): Promise<NodeHttp | null> {
	const proc = (globalThis as { process?: { versions?: { node?: string } } }).process;
	if (proc?.versions?.node === undefined) {
		return null;
	}
	const specifier = protocol === "https:" ? "node:https" : "node:http";
	return import(specifier).then(
		(module: { default?: NodeHttp } & NodeHttp) => module.default ?? module,
		() => null,
	);
}

/** dns.lookup with every answer checked: one private address refuses the host. */
async function guardedLookup() {
	const dns = (await import("node:dns")) as unknown as {
		lookup(
			host: string,
			options: { all: true },
			cb: (e: Error | null, a: LookupAddress[]) => void,
		): void;
	};
	return (host: string, options: { all?: boolean }, callback: LookupCallback) => {
		dns.lookup(host, { all: true }, (error, addresses) => {
			if (error !== null) {
				callback(error);
				return;
			}
			const first = addresses[0];
			if (first === undefined || !addresses.every((a) => publicAddress(a.address))) {
				callback(new NonPublicAddressError(host));
				return;
			}
			if (options.all === true) {
				callback(null, addresses);
				return;
			}
			callback(null, first.address, first.family);
		});
	};
}

function toResponse(res: NodeResponse): Response {
	const status = res.statusCode ?? 502;
	const headers = new Headers();
	for (const [key, value] of Object.entries(res.headers)) {
		for (const one of [value ?? []].flat()) {
			headers.append(key, one);
		}
	}
	if (status < 200 || status > 299 || status === 204) {
		res.destroy();
		return new Response(null, { status: status < 200 ? 502 : status, headers });
	}
	const iterator = res[Symbol.asyncIterator]();
	const body = new ReadableStream<Uint8Array>({
		pull: async (controller) => {
			const next = await iterator.next();
			if (next.done === true) {
				controller.close();
				return;
			}
			controller.enqueue(new Uint8Array(next.value));
		},
		cancel: () => res.destroy(),
	});
	return new Response(body, { status, headers });
}
