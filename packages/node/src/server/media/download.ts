import { content, httpUrl } from "../mcp/download";
import { allowsMime } from "../uploads/mime";
import { publicHost } from "./addresses";
import type { ResolvedMedia } from "./config";
import { publicFetch } from "./fetch";
import { type Incoming, MediaRefusal } from "./ingest";

/**
 * A URL import (UrlFetcher): http(s) on an allowed public host, no redirect,
 * a 2xx answer, an accepted type (header and content), at most maxSize bytes.
 */
export async function download(media: ResolvedMedia, raw: string): Promise<Incoming> {
	const url = httpUrl(raw);
	if (url === null || !publicHost(url.hostname) || !hostAllowed(media, url.hostname)) {
		throw new MediaRefusal("blocked_url");
	}
	const response = await answer(media, url);
	const file = await content(response, { maxSize: media.maxSize, accept: media.accept });
	if (typeof file === "string") {
		throw new MediaRefusal(file as MediaRefusal["reason"]);
	}
	return { bytes: file.bytes, name: fileName(url), claimed: file.type };
}

/** The 2xx answer whose declared type is accepted; anything else is refused. */
async function answer(media: ResolvedMedia, url: URL): Promise<Response> {
	const signal = AbortSignal.timeout(media.timeoutMs);
	const fetcher = media.fetch ?? publicFetch;
	const response = await Promise.resolve(url.href)
		.then((href) => fetcher(href, { signal }))
		.catch((error: unknown) => {
			const blocked = chain(error).some(
				(e) => (e as { code?: unknown }).code === "ENONPUBLIC",
			);
			throw new MediaRefusal(blocked ? "blocked_url" : "download_failed", { cause: error });
		});
	if (!response.ok) {
		await response.body?.cancel().catch(() => null);
		throw new MediaRefusal("download_failed");
	}
	const header = (response.headers.get("content-type") ?? "").split(";")[0]?.trim() ?? "";
	if (header !== "" && !allowsMime(header.toLowerCase(), media.accept)) {
		await response.body?.cancel().catch(() => null);
		throw new MediaRefusal("mime_not_allowed");
	}
	return response;
}

function hostAllowed(media: ResolvedMedia, host: string): boolean {
	const glob = (pattern: string) =>
		new RegExp(
			`^${pattern
				.toLowerCase()
				.replaceAll(/[.+?^${}()|[\]\\]/g, "\\$&")
				.replaceAll("*", ".*")}$`,
		);
	return (
		media.allowedHosts.length === 0 ||
		media.allowedHosts.some((pattern) => glob(pattern).test(host.toLowerCase()))
	);
}

/** An error and its causes. */
function chain(error: unknown): unknown[] {
	const out: unknown[] = [];
	for (let at = error; at instanceof Error && out.length < 10; at = at.cause) {
		out.push(at);
	}
	return out;
}

/** The URL's last path segment made safe, or a generated name when it has no extension. */
function fileName(url: URL): string {
	const base = url.pathname.split("/").at(-1) ?? "";
	const safe = base.replaceAll(/[^A-Za-z0-9._-]/g, "_");
	return safe !== "" && safe.includes(".")
		? safe
		: `download_${Math.floor(Date.now() / 1000)}.bin`;
}
