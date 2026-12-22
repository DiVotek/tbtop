import { Database } from "bun:sqlite";
import { describe, expect, test } from "bun:test";
import { PGlite } from "@electric-sql/pglite";
import { DummyDriver, Kysely, MysqlAdapter, MysqlIntrospector, MysqlQueryCompiler } from "kysely";
import { BunSqliteDialect } from "kysely-bun-sqlite";
import { PGliteDialect } from "kysely-pglite-dialect";
import sharp from "sharp";
import { MediaLibrary, type MediaStore, memoryDisk, memoryMedia } from "../src";
import { createMediaTables, kyselyMedia } from "../src/adapters/kysely";
import { sharpMedia } from "../src/adapters/sharp";
import { publicAddress, publicHost } from "../src/server/media/addresses";
import { exifOrientation, imageSize } from "../src/server/media/images";

const png = async (width: number, height: number) =>
	new Uint8Array(
		await sharp({ create: { width, height, channels: 3, background: "blue" } })
			.png()
			.toBuffer(),
	);

function library(
	store: MediaStore = memoryMedia(),
	profiles?: Record<string, [number] | [number, number]>,
) {
	const disk = memoryDisk();
	const media = new MediaLibrary(
		{ store, images: sharpMedia(sharp), ...(profiles ? { profiles } : {}) },
		{ disks: { public: disk } },
	);
	return { media, disk };
}

describe("regenerate", () => {
	test("builds missing variants, and with force rebuilds and drops what no longer applies", async () => {
		const store = memoryMedia();
		const before = library(store, { thumb: [100, 100] });
		const row = await before.media.add(new File([await png(800, 400)], "p.png"));
		await before.media.add(new File(["%PDF-1.7"], "d.pdf"));
		await before.media.add(new File(['<svg xmlns="http://www.w3.org/2000/svg"/>'], "s.svg"));
		expect(Object.keys(row.sizes)).toEqual(["thumb"]);

		const after = new MediaLibrary(
			{
				store,
				images: sharpMedia(sharp),
				profiles: { thumb: [200, 200], wide: [1600], sm: [640] },
			},
			{ disks: { public: before.disk } },
		);
		const added = await after.regenerate();
		expect(added).toEqual({ media: 1, variants: 1, failed: [] });
		expect(Object.keys((await store.find(row.id))?.sizes ?? {}).sort()).toEqual([
			"sm",
			"thumb",
		]);
		expect((await store.find(row.id))?.sizes.thumb?.width).toBe(100);

		const forced = await after.regenerate({ force: true, profiles: ["thumb"] });
		expect(forced).toMatchObject({ media: 1, variants: 1 });
		expect((await store.find(row.id))?.sizes.thumb?.width).toBe(200);
		expect(
			await after.regenerate({ profiles: ["nope"] }).catch((e: Error) => e.message),
		).toMatch(/Unknown profile\(s\): nope/);
	});

	test("with force, a variant that fails to encode keeps its old file", async () => {
		const { media, disk } = library(memoryMedia(), { thumb: [100, 100], wide: [400] });
		const row = await media.add(new File([await png(800, 400)], "p.png"));
		const failing = new MediaLibrary(
			{
				store: media.store,
				images: { variant: async () => null },
				profiles: { thumb: [100, 100], wide: [1600] },
			},
			{ disks: { public: disk } },
		);
		expect(await failing.regenerate({ force: true })).toMatchObject({ variants: 0 });
		const sizes = (await media.store.find(row.id))?.sizes ?? {};
		expect(Object.keys(sizes)).toEqual(["thumb"]);
		expect(disk.files.has(sizes.thumb?.path ?? "")).toBe(true);
		expect(disk.files.has(row.sizes.wide?.path ?? "")).toBe(false);
		const bare = new MediaLibrary({ store: media.store }, { disks: { public: disk } });
		expect(await bare.regenerate({ force: true })).toMatchObject({ media: 0 });
		expect(Object.keys((await media.store.find(row.id))?.sizes ?? {})).toEqual(["thumb"]);
	});

	test("a row whose original is gone is skipped", async () => {
		const { media, disk } = library();
		await media.add(new File([await png(800, 400)], "p.png"));
		disk.files.clear();
		expect(await media.regenerate({ force: true })).toEqual({
			media: 0,
			variants: 0,
			failed: [],
		});
	});
});

describe("kyselyMedia", () => {
	const dialects: [string, () => Promise<Kysely<unknown>>][] = [
		[
			"SQLite",
			async () =>
				new Kysely({
					dialect: new BunSqliteDialect({ database: new Database(":memory:") }),
				}),
		],
		["Postgres", async () => new Kysely({ dialect: new PGliteDialect(new PGlite()) })],
	];
	test("on MySQL the id references are unsigned like the ids", async () => {
		const sql: string[] = [];
		const db = new Kysely<unknown>({
			dialect: {
				createAdapter: () => new MysqlAdapter(),
				createDriver: () => new DummyDriver(),
				createIntrospector: (k) => new MysqlIntrospector(k),
				createQueryCompiler: () => new MysqlQueryCompiler(),
			},
			log: (event) => {
				sql.push(event.query.sql);
			},
		});
		await createMediaTables(db, { dialect: "mysql" });
		expect(sql.join("\n")).toContain("`parent_id` bigint unsigned references");
		expect(sql.join("\n")).toContain("`folder_id` bigint unsigned references");
	});
	for (const [name, open] of dialects) {
		test(`stores rows and folders on ${name}`, async () => {
			const db = await open();
			await createMediaTables(db);
			await createMediaTables(db);
			const store = kyselyMedia(db);
			const { media } = library(store);
			const folder = await store.insertFolder({ name: "Photos", parentId: null });
			await store.insertFolder({ name: "Inner", parentId: folder.id });
			const row = await media.add(new File([await png(800, 400)], "P 100%.png"), {
				folderId: folder.id,
				alt: "A",
			});
			expect(row).toMatchObject({
				name: "P 100%.png",
				folderId: folder.id,
				alt: "A",
				width: 800,
				tags: [],
			});
			expect(row.createdAt).toBeInstanceOf(Date);
			expect(Object.keys(row.sizes).sort()).toEqual(["sm", "thumb"]);
			const list = await store.list({
				folderId: folder.id,
				search: "p 1",
				sort: "name",
				dir: "asc",
				offset: 0,
				limit: 10,
			});
			expect(list.total).toBe(1);
			expect(
				(
					await store.list({
						folderId: folder.id,
						search: "_",
						sort: "name",
						dir: "asc",
						offset: 0,
						limit: 10,
					})
				).total,
			).toBe(0);
			expect((await store.update(row.id, { tags: ["x"], folderId: null }))?.tags).toEqual([
				"x",
			]);
			expect((await store.folders(folder.id)).map((f) => f.name)).toEqual(["Inner"]);
			expect(await store.deleteFolder(folder.id)).toBe("not_empty");
			expect(await store.rasterAfter(0, 10)).toHaveLength(1);
			await media.remove(row);
			expect(await store.find(row.id)).toBeNull();
			const inner = (await store.folders(folder.id))[0];
			expect(await store.deleteFolder(inner?.id ?? 0)).toBe("deleted");
			expect(await store.deleteFolder(999)).toBe("missing");
		});
	}
});

describe("images and addresses", () => {
	test("reads sizes from headers and swaps sides for a turned JPEG", async () => {
		expect(imageSize(await png(30, 20))).toEqual({ width: 30, height: 20 });
		const jpeg = new Uint8Array(
			await sharp({ create: { width: 30, height: 20, channels: 3, background: "red" } })
				.jpeg()
				.withMetadata({ orientation: 6 })
				.toBuffer(),
		);
		expect(exifOrientation(jpeg)).toBe(6);
		expect(imageSize(jpeg)).toEqual({ width: 20, height: 30 });
		for (const format of ["webp", "gif"] as const) {
			const bytes = new Uint8Array(
				await sharp({ create: { width: 7, height: 5, channels: 4, background: "red" } })
					[format]()
					.toBuffer(),
			);
			expect(imageSize(bytes)).toEqual({ width: 7, height: 5 });
		}
		expect(imageSize(new TextEncoder().encode("%PDF"))).toBeNull();
	});

	test("only public unicast addresses pass", () => {
		const cases: Record<string, boolean> = {
			"93.184.216.34": true,
			"2606:4700::1111": true,
			"127.0.0.1": false,
			"10.0.0.1": false,
			"192.168.1.1": false,
			"169.254.169.254": false,
			"100.64.0.1": false,
			"0.1.2.3": false,
			"198.18.0.1": false,
			"::1": false,
			"fd00::1": false,
			"fe80::1": false,
			"::ffff:127.0.0.1": false,
			"64:ff9b::a9fe:a9fe": false,
			"64:ff9b::5db8:d822": true,
			"::": false,
			"not-an-ip": false,
		};
		for (const [ip, want] of Object.entries(cases)) {
			expect([ip, publicAddress(ip)]).toEqual([ip, want]);
		}
		expect([publicHost("example.com"), publicHost("x.localhost"), publicHost("[::1]")]).toEqual(
			[true, false, false],
		);
	});
});
