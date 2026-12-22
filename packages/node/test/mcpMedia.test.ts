import { beforeEach, describe, expect, test } from "bun:test";
import { createAdmin, defineAbility, definePage, Effects, memoryDisk, memoryMedia } from "../src";

const PNG = new Uint8Array([
	0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0,
	4, 0, 0, 0, 2,
]);
const store = memoryMedia();
const fetched: string[] = [];
let ran: Record<string, unknown> | null = null;

beforeEach(() => {
	store.rows.length = 0;
	fetched.length = 0;
	ran = null;
});

const page = definePage({
	path: "post",
	title: "Post",
	view: (s) =>
		s
			.form("post", [
				s.text("title"),
				s.media("logo").accept(["image/*"]),
				s.media("gallery").multiple(),
				s.upload("cover"),
			])
			.record({ title: "Hi", logo: null, gallery: [3], cover: "uploads/old.png" })
			.onSubmit(({ form }) => {
				ran = form;
				return Effects.make().notify("Saved");
			}),
});

function admin(gate?: string) {
	return createAdmin({
		allowGuests: true,
		prefix: "/admin",
		pages: [page],
		disks: { public: memoryDisk() },
		media: {
			store,
			...(gate === undefined ? {} : { gate }),
			fetch: async (url) => {
				fetched.push(url);
				return url.endsWith(".pdf")
					? new Response("%PDF-1.7", { headers: { "content-type": "application/pdf" } })
					: new Response(PNG, { headers: { "content-type": "image/png" } });
			},
		},
		mcp: { authenticate: () => ({ name: "agent" }) },
	});
}

async function call(target: ReturnType<typeof createAdmin>, name: string, args: unknown) {
	const res = await target.handle(
		new Request("http://x/admin/mcp", {
			method: "POST",
			headers: { "content-type": "application/json" },
			body: JSON.stringify({
				jsonrpc: "2.0",
				id: 1,
				method: "tools/call",
				params: { name, arguments: args },
			}),
		}),
	);
	const body = (await res?.json()) as {
		result: { content: { text: string }[]; isError?: boolean };
	};
	return {
		data: JSON.parse(body.result.content[0]?.text ?? "null"),
		isError: body.result.isError === true,
	};
}

describe("MCP media fields by URL", () => {
	test("with a media library, media fields take {url}; uploads still need fetchRemote", async () => {
		const { data } = await call(admin(), "search", { page: "post" });
		const form = data.executables[0];
		expect(form.fields.find((f: { name: string }) => f.name === "logo")).toMatchObject({
			kind: "media",
			value: "{url}",
			accept: ["image/*"],
		});
		expect(form.excludedFields.map((f: { name: string }) => f.name)).toEqual(["cover"]);
	});

	test("a {url} is imported with its alt and name, and reaches the handler as the item's id", async () => {
		const result = await call(admin(), "execute", {
			id: "post:post",
			form: {
				title: "Hi",
				logo: { url: "https://cdn.example/logo.png", alt: "Logo", name: "Brand" },
				gallery: [3, { url: "https://cdn.example/b.png" }],
			},
		});
		expect(result.isError).toBe(false);
		expect(store.rows.map((r) => [r.name, r.alt])).toEqual([
			["Brand", "Logo"],
			["b.png", null],
		]);
		expect(ran).toMatchObject({ logo: store.rows[0]?.id, gallery: [3, store.rows[1]?.id] });
	});

	test("an item outside the field's accept list is removed again; a private URL is blocked", async () => {
		const pdf = await call(admin(), "execute", {
			id: "post:post",
			form: { logo: { url: "https://cdn.example/a.pdf" } },
		});
		expect(pdf.data.message).toBe("logo: This file type is not allowed.");
		expect(store.rows).toHaveLength(0);
		const blocked = await call(admin(), "execute", {
			id: "post:post",
			form: { logo: { url: "http://127.0.0.1/a.png" } },
		});
		expect(blocked.data.message).toBe(
			"logo: The URL is not allowed (blocked for security reasons).",
		);
		expect(fetched).toEqual(["https://cdn.example/a.pdf"]);
	});

	test("a user the media gate keeps out sees media fields excluded", async () => {
		defineAbility("media.mcp", () => false);
		const { data } = await call(admin("media.mcp"), "search", { page: "post" });
		const names = data.executables[0].excludedFields.map((f: { name: string }) => f.name);
		expect(names).toEqual(["logo", "gallery", "cover"]);
		const refused = await call(admin("media.mcp"), "execute", {
			id: "post:post",
			form: { logo: { url: "https://cdn.example/x.png" } },
		});
		expect(refused.isError).toBe(true);
		expect(fetched).toEqual([]);
	});
});
