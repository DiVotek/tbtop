import type { Admin, InertiaPage } from "../../src";

export type Visit = (url: string, init?: RequestInit & { inertia?: boolean }) => Promise<Response>;

/** A browser over admin.handle: keeps its cookies, speaks Inertia when asked, follows nothing. */
export function browser(admin: Admin, version = "v1"): Visit {
	const jar = new Map<string, string>();
	return async (url, init = {}) => {
		const headers = new Headers(init.headers);
		const own = [...jar].map(([name, value]) => `${name}=${value}`);
		headers.set("cookie", [headers.get("cookie"), ...own].filter(Boolean).join("; "));
		if (typeof init.body === "string" && !headers.has("content-type")) {
			headers.set("content-type", "application/json");
		}
		if (init.inertia === true) {
			headers.set("x-inertia", "true");
			headers.set("x-inertia-version", version);
		}
		const res = await admin.handle(new Request(`http://x${url}`, { ...init, headers }));
		if (res === null) {
			throw new TypeError(`${url} fell through`);
		}
		for (const line of res.headers.getSetCookie()) {
			const [pair = ""] = line.split(";");
			const [name = "", ...value] = pair.split("=");
			if (/Max-Age=0\b/.test(line)) {
				jar.delete(name);
			} else {
				jar.set(name, value.join("="));
			}
		}
		return res;
	};
}

/** The JSON page of an Inertia visit. */
export async function visitPage(visit: Visit, url: string): Promise<InertiaPage> {
	return (await (await visit(url, { inertia: true })).json()) as InertiaPage;
}
