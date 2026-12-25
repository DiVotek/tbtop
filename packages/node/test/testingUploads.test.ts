import { describe, expect, test } from "bun:test";
import { createAdmin, definePage, Effects, memoryDisk } from "../src";
import { memoryDriver } from "../src/adapters/memory";
import { testAdmin } from "../src/testing";

let saved: Record<string, unknown> | null = null;

const settingsPage = definePage({
	path: "settings",
	title: "Settings",
	view: (s) =>
		s
			.form("settings", [
				s.text("name"),
				s.upload("logo").accept("image/*"),
				s.upload("gallery").multiple(),
				s.section({ title: "Brand" }, [s.upload("icon")]),
			])
			.record({
				name: "Shop",
				logo: "logos/a.png",
				gallery: ["g/1.png", "g/2.png"],
				icon: "icons/i.png",
			})
			.onSubmit(({ form }) => {
				saved = form;
				return Effects.make().notify("Saved");
			}),
});

const admin = createAdmin({
	prefix: "/admin",
	pages: [settingsPage],
	driver: memoryDriver(),
	disks: { public: memoryDisk() },
});

describe("testing API: stored uploads", () => {
	// The page hands a stored upload over as {path, url}; the client posts back
	// only the path, and the tester submits the prefilled record the same way.
	test("a form saved with its uploads untouched sends their paths", async () => {
		const page = await testAdmin(admin, { as: { id: 1 } }).page(settingsPage);
		(await page.form("settings").fill({ name: "Shop 2" }).submit())
			.assertHasNoErrors()
			.assertNotified("Saved");
		expect(saved).toMatchObject({
			logo: "logos/a.png",
			gallery: ["g/1.png", "g/2.png"],
			icon: "icons/i.png",
		});
	});
});

const stored = (path: string) => ({ path, url: `/storage/${path}` });

const brandPage = definePage({
	path: "brand",
	title: "Brand",
	view: (s) =>
		s.stack([
			s
				.form("brand", [
					s.upload("logo").accept("image/*"),
					s.repeater("slides").fields([s.text("title"), s.upload("image")]),
				])
				.record({
					logo: "uploads/logo.png",
					slides: [{ title: "One", image: "uploads/one.png" }],
				}),
			s
				.action("editLogo")
				.modal("Logo", s.form("logoForm", [s.upload("logo")]))
				.query(() => ({ logo: "uploads/modal.png" })),
		]),
});

const brandAdmin = createAdmin({
	prefix: "/admin",
	pages: [brandPage],
	driver: memoryDriver(),
	disks: { public: memoryDisk() },
});

describe("stored uploads ship with their URLs", () => {
	// Without a URL the field shows the file's name beside an empty grey thumbnail.
	test("in a repeater row and in a modal's form, not only at the form's top level", async () => {
		const page = await testAdmin(brandAdmin, { as: { id: 1 } }).page(brandPage);
		page.assertFieldValue("logo", stored("uploads/logo.png")).assertFieldValue("slides", [
			{ title: "One", image: stored("uploads/one.png") },
		]);
		(await page.openAction("editLogo", { row: { id: 1 } })).assertFormData({
			logo: stored("uploads/modal.png"),
		});
	});
});
