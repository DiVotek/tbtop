import { beforeEach, describe, expect, test } from "bun:test";
import sharp from "sharp";
import {
	createAdmin,
	defineAbility,
	type MediaConfig,
	type MediaItem,
	mediaLibraryPage,
	memoryDisk,
	memoryMedia,
	NonPublicAddressError,
	publicFetch,
} from "../src";
import { sharpMedia } from "../src/adapters/sharp";
import { browser, visitPage } from "./support/browser";

const png = async (width: number, height: number) =>
	new Uint8Array(
		await sharp({ create: { width, height, channels: 3, background: "red" } })
			.png()
			.toBuffer(),
	);

let disk = memoryDisk();
let store = memoryMedia();
let fetched: string[] = [];

function make(media: Partial<MediaConfig> = {}, extra: Record<string, unknown> = {}) {
	return createAdmin({
		prefix: "/admin",
		allowGuests: true,
		disks: { public: disk },
		media: { store, images: sharpMedia(sharp), ...media },
		pages: [mediaLibraryPage()],
		...extra,
	});
}

beforeEach(() => {
	disk = memoryDisk();
	store = memoryMedia();
	fetched = [];
});

async function upload(visit: ReturnType<typeof browser>, file: File, folderId?: number) {
	const body = new FormData();
	body.append("file", file);
	if (folderId !== undefined) {
		body.append("folderId", String(folderId));
	}
	const res = await visit("/admin/api/media/upload", { method: "POST", body });
	return { status: res.status, body: (await res.json()) as MediaItem & { message?: string } };
}

const jsonInit = (method: string, body: unknown) => ({ method, body: JSON.stringify(body) });

describe("media library page", () => {
	test("renders a mediaLibrary node in the Content group", async () => {
		const page = await visitPage(browser(make()), "/admin/media-library");
		expect(JSON.stringify(page.props)).toContain('"kind":"mediaLibrary"');
		expect(JSON.stringify(page.props)).toContain("Media Library");
	});
});

describe("upload", () => {
	test("stores the original, its dimensions and the variants that fit", async () => {
		const visit = browser(make());
		const { status, body } = await upload(visit, new File([await png(800, 400)], "photo.png"));
		expect(status).toBe(201);
		expect(body).toMatchObject({
			name: "photo.png",
			mime: "image/png",
			width: 800,
			height: 400,
		});
		expect(body.url).toMatch(/^\/storage\/tbtop-media\/\w{40}\.png$/);
		expect(Object.keys(body.sizes).sort()).toEqual(["sm", "thumb"]);
		expect(body.sizes.thumb).toMatchObject({ width: 320, height: 160, mime: "image/webp" });
		expect(body.sizes.sm).toMatchObject({ width: 640, height: 320 });
		expect(body.createdAt).toMatch(/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\+00:00$/);
		expect(disk.files.size).toBe(3);
	});

	test("a cover profile fills its box and each profile keeps its own format", async () => {
		const visit = browser(
			make({
				profiles: { card: { width: 100, height: 100, fit: "cover", format: "jpeg" } },
			}),
		);
		const { body } = await upload(visit, new File([await png(300, 150)], "wide.png"));
		expect(body.sizes.card).toMatchObject({ width: 100, height: 100, mime: "image/jpeg" });
		expect(body.sizes.card?.url).toMatch(/-card\.jpg$/);
	});

	test("an unknown profile format fails at startup", () => {
		expect(() => make({ profiles: { x: { width: 10, format: "gif" as never } } })).toThrow(
			/unknown conversion format/,
		);
		expect(() => make({ profiles: { x: { width: 10, fit: "cover" } } })).toThrow(
			/needs a height/,
		);
		for (const quality of [0, 101, 80.5, Number.NaN]) {
			expect(() => make({ profiles: { x: { width: 10, quality } } })).toThrow(
				/whole number from 1 to 100/,
			);
		}
	});

	test("without an image adapter an image keeps its size but gets no variants", async () => {
		const visit = browser(make({ images: undefined }));
		const { body } = await upload(visit, new File([await png(800, 400)], "p.png"));
		expect(body).toMatchObject({ width: 800, height: 400, sizes: {} });
	});

	test("a non-raster file has null dimensions and no sizes", async () => {
		const { body } = await upload(browser(make()), new File(["%PDF-1.7"], "doc.pdf"));
		expect(body).toMatchObject({
			mime: "application/pdf",
			width: null,
			height: null,
			sizes: {},
		});
		expect(body).toMatchObject({ description: null, tags: [], alt: null, folderId: null });
	});

	test("an SVG is sanitized; a broken or disguised one is refused", async () => {
		const visit = browser(make());
		const dirty =
			'<svg xmlns="http://www.w3.org/2000/svg" onload="x()"><script>x()</script><rect/></svg>';
		const { body } = await upload(visit, new File([dirty], "logo.svg"));
		const stored = await disk.files.get(body.url.replace("/storage/", ""))?.text();
		expect(stored).toBe('<svg xmlns="http://www.w3.org/2000/svg"><rect></rect></svg>');
		const html = `<!-- x --><svg xmlns="http://www.w3.org/2000/svg"><script>x()</script></svg>`;
		expect(
			(await upload(visit, new File([html], "a.txt", { type: "text/html" }))).body.mime,
		).toBe("image/svg+xml");
		const broken = await upload(visit, new File(["<svg><g></svg>"], "b.svg"));
		expect(broken).toMatchObject({
			status: 422,
			body: { message: "This file is corrupted or is not a valid SVG." },
		});
		const disguised = await upload(visit, new File([await png(2, 2)], "c.svg"));
		expect(disguised.status).toBe(422);
	});

	test("HTML and the XML family are refused even when text/* is accepted", async () => {
		const visit = browser(make({ accept: ["text/*", "application/*"] }));
		for (const body of [
			"<html><script>alert(1)</script></html>",
			'<?xml version="1.0"?><x/>',
		]) {
			expect(
				(await upload(visit, new File([body], "x.txt", { type: "text/plain" }))).status,
			).toBe(422);
		}
		expect(
			(await upload(visit, new File(["plain"], "a.txt", { type: "text/plain" }))).status,
		).toBe(201);
	});

	test("type and size limits answer 422 with the media message", async () => {
		const visit = browser(make({ accept: ["image/*"], maxSize: 1000 }));
		const pdf = await upload(visit, new File(["%PDF-1.7"], "doc.pdf"));
		expect(pdf).toMatchObject({
			status: 422,
			body: { message: "This file type is not allowed." },
		});
		const big = await upload(visit, new File([new Uint8Array(2000)], "big.png"));
		expect(big.body.message).toBe("The file exceeds the maximum allowed size.");
		const none = await visit("/admin/api/media/upload", {
			method: "POST",
			body: new FormData(),
		});
		expect(none.status).toBe(422);
	});

	test("folderId must name a folder", async () => {
		const visit = browser(make());
		expect(
			(await upload(visit, new File(["a"], "a.txt", { type: "text/plain" }), 9)).status,
		).toBe(422);
		const folder = await store.insertFolder({ name: "Docs", parentId: null });
		const { body } = await upload(
			visit,
			new File(["a"], "a.txt", { type: "text/plain" }),
			folder.id,
		);
		expect(body.folderId).toBe(folder.id);
	});

	test("a failed variant write leaves nothing on the disk", async () => {
		const failing = {
			...disk,
			put: async (
				path: string,
				...rest: Parameters<typeof disk.put> extends [string, ...infer R] ? R : never
			) => {
				if (path.includes("-sm.")) {
					throw new Error("disk full");
				}
				return disk.put(path, ...rest);
			},
		};
		const visit = browser(
			createAdmin({
				prefix: "/admin",
				allowGuests: true,
				disks: { public: failing },
				media: { store, images: sharpMedia(sharp) },
				pages: [],
			}),
		);
		const res = await upload(visit, new File([await png(800, 400)], "p.png"));
		expect(res.status).toBe(500);
		expect(disk.files.size).toBe(0);
		expect(store.rows).toHaveLength(0);
	});
});

describe("index", () => {
	async function seed() {
		const visit = browser(make());
		const folder = await store.insertFolder({ name: "Inner", parentId: null });
		await store.insertFolder({ name: "Child", parentId: folder.id });
		for (const [name, bytes] of [
			["b.txt", "bb"],
			["a 100%.txt", "a"],
			["c.txt", "ccc"],
		] as const) {
			await upload(visit, new File([bytes], name, { type: "text/plain" }));
		}
		await upload(visit, new File(["x"], "inside.txt", { type: "text/plain" }), folder.id);
		return { visit, folder };
	}
	const list = async (visit: ReturnType<typeof browser>, query = "") =>
		(await (await visit(`/admin/api/media${query}`)).json()) as {
			data: MediaItem[];
			folders: { name: string }[];
			total: number;
			page: number;
			perPage: number;
		};

	test("lists the root's files and child folders; a folder lists its own", async () => {
		const { visit, folder } = await seed();
		const root = await list(visit);
		expect(root).toMatchObject({ total: 3, page: 1, perPage: 24 });
		expect(root.folders.map((f) => f.name)).toEqual(["Inner"]);
		const inner = await list(visit, `?folder=${folder.id}`);
		expect(inner.data.map((m) => m.name)).toEqual(["inside.txt"]);
		expect(inner.folders.map((f) => f.name)).toEqual(["Child"]);
		expect((await list(visit, "?folder=abc")).total).toBe(0);
		expect((await list(visit, "?folder[]=1")).total).toBe(3);
	});

	test("searches literally, sorts on whitelisted columns and paginates", async () => {
		const { visit } = await seed();
		expect((await list(visit, "?search=%25")).data.map((m) => m.name)).toEqual(["a 100%.txt"]);
		expect((await list(visit, "?search=_")).total).toBe(0);
		const byName = await list(visit, "?sort=name&dir=asc");
		expect(byName.data.map((m) => m.name)).toEqual(["a 100%.txt", "b.txt", "c.txt"]);
		const bySize = await list(visit, "?sort=size&dir=desc");
		expect(bySize.data.map((m) => m.size)).toEqual([3, 2, 1]);
		const newest = await list(visit, "?sort=id;drop");
		expect(newest.data[0]?.name).toBe("c.txt");
		const page = await list(visit, "?perPage=2&page=2&sort=name&dir=asc");
		expect(page).toMatchObject({ total: 3, page: 2, perPage: 2 });
		expect(page.data.map((m) => m.name)).toEqual(["c.txt"]);
	});
});

describe("one item", () => {
	test("show, update, download and delete", async () => {
		const visit = browser(make());
		const { body } = await upload(visit, new File([await png(800, 400)], "p.png"));
		expect((await (await visit(`/admin/api/media/${body.id}`)).json()).name).toBe("p.png");
		expect((await visit("/admin/api/media/999")).status).toBe(404);
		const folder = await store.insertFolder({ name: "F", parentId: null });
		const patched = await visit(
			`/admin/api/media/${body.id}`,
			jsonInit("PATCH", {
				name: "n.png",
				alt: "Alt",
				description: "D",
				tags: ["a"],
				folderId: folder.id,
			}),
		);
		expect(await patched.json()).toMatchObject({
			name: "n.png",
			alt: "Alt",
			description: "D",
			tags: ["a"],
			folderId: folder.id,
		});
		const tooMany = await visit(
			`/admin/api/media/${body.id}`,
			jsonInit("PATCH", { tags: Array(31).fill("t") }),
		);
		expect(tooMany.status).toBe(422);
		const long = await visit(
			`/admin/api/media/${body.id}`,
			jsonInit("PATCH", { tags: ["x".repeat(51)] }),
		);
		expect(long.status).toBe(422);
		const file = await visit(`/admin/api/media/${body.id}/download`);
		expect(file.headers.get("content-disposition")).toContain('attachment; filename="n.png"');
		expect(file.headers.get("x-content-type-options")).toBe("nosniff");
		expect((await visit(`/admin/api/media/${body.id}`, { method: "DELETE" })).status).toBe(204);
		expect(disk.files.size).toBe(0);
		expect((await visit(`/admin/api/media/${body.id}/download`)).status).toBe(404);
	});

	test("download answers 404 when the file is gone from its disk", async () => {
		const visit = browser(make());
		const { body } = await upload(visit, new File(["a"], "a.txt", { type: "text/plain" }));
		disk.files.clear();
		expect((await visit(`/admin/api/media/${body.id}/download`)).status).toBe(404);
	});

	test("replace stores the new file before deleting the old one", async () => {
		const visit = browser(make());
		const { body } = await upload(visit, new File([await png(800, 400)], "old.png"));
		const form = new FormData();
		form.append("file", new File(["<svg><g></svg>"], "bad.svg"));
		expect(
			(await visit(`/admin/api/media/${body.id}/replace`, { method: "POST", body: form }))
				.status,
		).toBe(422);
		expect(disk.files.has(body.url.replace("/storage/", ""))).toBe(true);
		const good = new FormData();
		good.append("file", new File(["hello"], "new.txt", { type: "text/plain" }));
		const res = await visit(`/admin/api/media/${body.id}/replace`, {
			method: "POST",
			body: good,
		});
		expect(await res.json()).toMatchObject({
			id: body.id,
			name: "new.txt",
			mime: "text/plain",
			sizes: {},
			width: null,
		});
		expect(disk.files.size).toBe(1);
	});
});

describe("folders", () => {
	test("create, nest, rename, move and refuse a cycle", async () => {
		const visit = browser(make());
		const a = await (
			await visit("/admin/api/media/folders", jsonInit("POST", { name: "A" }))
		).json();
		const b = await (
			await visit("/admin/api/media/folders", jsonInit("POST", { name: "B", parentId: a.id }))
		).json();
		expect(b).toMatchObject({ name: "B", parentId: a.id });
		expect(
			(await visit("/admin/api/media/folders", jsonInit("POST", { name: "" }))).status,
		).toBe(422);
		const renamed = await visit(
			`/admin/api/media/folders/${a.id}`,
			jsonInit("PATCH", { name: "Z" }),
		);
		expect((await renamed.json()).name).toBe("Z");
		const cycle = await visit(
			`/admin/api/media/folders/${a.id}`,
			jsonInit("PATCH", { parentId: b.id }),
		);
		expect(await cycle.json()).toMatchObject({
			errors: {
				parentId: ["The folder cannot be moved into itself or one of its subfolders."],
			},
		});
		const flat = await (await visit("/admin/api/media/folders")).json();
		expect(flat.map((f: { name: string }) => f.name)).toEqual(["B", "Z"]);
		expect(
			(await visit("/admin/api/media/folders/99", jsonInit("PATCH", { name: "x" }))).status,
		).toBe(404);
	});

	test("delete refuses a folder with files or subfolders (409)", async () => {
		const visit = browser(make());
		const parent = await store.insertFolder({ name: "P", parentId: null });
		const child = await store.insertFolder({ name: "C", parentId: parent.id });
		expect(
			(await visit(`/admin/api/media/folders/${parent.id}`, { method: "DELETE" })).status,
		).toBe(409);
		await upload(visit, new File(["a"], "a.txt", { type: "text/plain" }), child.id);
		const busy = await visit(`/admin/api/media/folders/${child.id}`, { method: "DELETE" });
		expect(await busy.json()).toEqual({ message: "The folder is not empty." });
		store.rows.length = 0;
		expect(
			(await visit(`/admin/api/media/folders/${child.id}`, { method: "DELETE" })).status,
		).toBe(204);
		expect((await visit("/admin/api/media/folders/99", { method: "DELETE" })).status).toBe(404);
	});
});

describe("URL import", () => {
	const fakeFetch = (response: () => Response) => async (url: string) => {
		fetched.push(url);
		return response();
	};
	const importUrl = (visit: ReturnType<typeof browser>, body: Record<string, unknown>) =>
		visit("/admin/api/media/import-url", jsonInit("POST", body));

	test("blocks private, local and non-http targets before any fetch", async () => {
		const visit = browser(make({ fetch: fakeFetch(() => new Response("x")) }));
		for (const url of [
			"http://127.0.0.1/x.png",
			"http://2130706433/x.png",
			"http://0x7f.1/x.png",
			"http://10.0.0.1/a",
			"http://169.254.169.254/latest",
			"http://[::1]/a",
			"http://[::ffff:127.0.0.1]/a",
			"http://localhost/a",
			"http://printer.local/a",
			"file:///etc/passwd",
			"ftp://example.com/a",
		]) {
			const res = await importUrl(visit, { url });
			expect(await res.json()).toEqual({
				message: "The URL is not allowed (blocked for security reasons).",
				errors: { file: ["The URL is not allowed (blocked for security reasons)."] },
			});
		}
		expect(fetched).toEqual([]);
	});

	test("imports a public file with its name, folder and variants", async () => {
		const image = await png(800, 400);
		const visit = browser(
			make({
				fetch: fakeFetch(
					() => new Response(image, { headers: { "content-type": "image/png" } }),
				),
			}),
		);
		const res = await importUrl(visit, {
			url: "https://cdn.example.com/a/photo%20one.png?x=1",
			name: "Hero",
		});
		expect(res.status).toBe(201);
		expect(await res.json()).toMatchObject({ name: "Hero", width: 800, mime: "image/png" });
		const unnamed = await (
			await importUrl(visit, { url: "https://cdn.example.com/raw" })
		).json();
		expect(unnamed.name).toMatch(/^download_\d+\.bin$/);
	});

	test("a non-2xx answer, a refused type or an oversized body is refused", async () => {
		const cases: [() => Response, string][] = [
			[
				() => new Response("no", { status: 404 }),
				"Could not download the file from the given URL.",
			],
			[
				() =>
					new Response(null, { status: 302, headers: { location: "http://127.0.0.1/" } }),
				"Could not download the file from the given URL.",
			],
			[
				() => new Response("<html>", { headers: { "content-type": "text/html" } }),
				"This file type is not allowed.",
			],
			[
				() => new Response(new Uint8Array(2000)),
				"The file exceeds the maximum allowed size.",
			],
		];
		for (const [response, message] of cases) {
			const visit = browser(make({ maxSize: 1000, fetch: fakeFetch(response) }));
			expect(
				(await (await importUrl(visit, { url: "https://example.com/f.bin" })).json())
					.message,
			).toBe(message);
		}
		expect(store.rows).toHaveLength(0);
	});

	test("allowed hosts are globs, matched case-insensitively", async () => {
		const visit = browser(
			make({
				urlImport: { allowedHosts: ["*.Example.com"] },
				fetch: fakeFetch(
					() => new Response("hi", { headers: { "content-type": "text/plain" } }),
				),
			}),
		);
		expect((await importUrl(visit, { url: "https://CDN.example.com/a.txt" })).status).toBe(201);
		expect((await importUrl(visit, { url: "https://other.org/a.txt" })).status).toBe(422);
	});

	test("the default fetch refuses, at lookup, a host that resolves to a private address", async () => {
		const error = await publicFetch("http://localhost:9/a.png", {
			signal: AbortSignal.timeout(5000),
		}).catch((e: unknown) => e);
		expect(error).toBeInstanceOf(NonPublicAddressError);
	});
});

describe("access", () => {
	test("guests get 401 behind a login page; the gate answers 403", async () => {
		const guarded = make({}, { allowGuests: false, loginPath: "/login" });
		expect((await browser(guarded)("/admin/api/media")).status).toBe(401);
		defineAbility(
			"media.manage",
			(user) => (user as { admin?: boolean } | null)?.admin === true,
		);
		const gated = make({ gate: "media.manage" });
		expect((await browser(gated)("/admin/api/media")).status).toBe(403);
		expect(() => make({ gate: "a,b" })).toThrow(/plain ability name/);
	});

	test("without media the API falls through to the 404 page", async () => {
		const admin = createAdmin({ prefix: "/admin", allowGuests: true, pages: [] });
		const res = await admin.handle(
			new Request("http://x/admin/api/media", { headers: { accept: "application/json" } }),
		);
		expect(res).toBeNull();
	});
});
