import { describe, expect, test } from "bun:test";
import { collectAttributes, createAdmin, definePage, runWithContext, S } from "../src";
import { memoryDriver } from "../src/adapters/memory";

// A field endpoint inside a repeater names its field by its dotted path
// (rows.products, no row index), so same-named row fields of two repeaters keep
// their own options (SelectOptionsHttpTest.php "Fields inside a repeater").
const productsOf = (label: string) => (s: S) =>
	s.select("products").query(() => [{ value: label.toLowerCase(), label }]);

const admin = createAdmin({
	allowGuests: true,
	prefix: "/admin",
	driver: memoryDriver() as never,
	pages: [
		definePage({
			path: "paths",
			title: "Paths",
			view: (s) =>
				s.form("main", [
					s.repeater("grid").fields([productsOf("Phone")(s)]),
					s
						.repeater("extras")
						.fields([
							productsOf("Case")(s),
							s.repeater("nested").fields([productsOf("Cable")(s)]),
						]),
				]),
		}),
	],
});

async function options(field: string) {
	const res = await admin.handle(
		new Request(`http://x/admin/paths/select-options/${field}`, {
			method: "POST",
			body: JSON.stringify({ search: "" }),
			headers: { "content-type": "application/json" },
		}),
	);
	return { status: res?.status, body: res?.status === 200 ? await res.json() : null };
}

describe("field endpoints inside a repeater", () => {
	test.each([
		["grid.products", "Phone"],
		["extras.products", "Case"],
		["extras.nested.products", "Cable"],
	])("%s is found by its path, not by the first field so named", async (path, label) => {
		const { status, body } = await options(path);
		expect(status).toBe(200);
		expect(body.options[0].label).toBe(label);
	});

	test("a bare name is still the first field so named", async () => {
		expect((await options("products")).body.options[0].label).toBe("Phone");
	});

	test("a path no field answers is a 404", async () => {
		expect((await options("extras.missing")).status).toBe(404);
	});
});

describe("translatable field attributes", () => {
	test("the locale map's own key names the field too", () => {
		const attributes = runWithContext({ contentLocales: ["en", "uk"] }, () => {
			const s = new S();
			return collectAttributes([
				s.text("title").label("Title").translatable(),
				s.repeater("items").fields([s.text("label").label("Label").translatable()]),
			]);
		});
		expect(attributes).toMatchObject({
			title: "Title",
			"title.en": "Title (en)",
			"title.uk": "Title (uk)",
			"items.*.label": "Label",
			"items.*.label.uk": "Label (uk)",
		});
	});
});
