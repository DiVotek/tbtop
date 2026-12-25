import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { mkdir, mkdtemp, readFile, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { installSkills } from "../src/skills/command";

let root: string;
let source: string;
let app: string;

const skillMd = (body: string) =>
	`---\nname: demo\ndescription: Demo skill. Use when testing.\n---\n\n${body}\n`;
const read = (path: string) => readFile(join(app, path), "utf8");
const present = (path: string) =>
	stat(join(app, path)).then(
		() => true,
		() => false,
	);

beforeEach(async () => {
	root = await mkdtemp(join(tmpdir(), "tbtop-skills-"));
	source = join(root, "skills");
	app = join(root, "app");
	await mkdir(join(source, "demo"), { recursive: true });
	await mkdir(app);
	await writeFile(join(source, "demo", "SKILL.md"), skillMd("v1"));
});

afterEach(() => rm(root, { recursive: true, force: true }));

describe("installSkills", () => {
	test("installs the shipped skills and lists them in AGENTS.md, keeping the app's text", async () => {
		await writeFile(join(app, "AGENTS.md"), "# App\n\nOwn rules.");
		const run = await installSkills(source, app);
		expect(run.stale).toEqual([]);
		expect(await read(".agents/skills/demo/SKILL.md")).toBe(skillMd("v1"));
		expect(await present(".agents/skills/demo/.installed-by-tbtop-admin-skills")).toBe(true);
		const agents = await read("AGENTS.md");
		expect(agents.startsWith("# App\n\nOwn rules.\n\n<!-- BEGIN tbtop-admin skills")).toBe(
			true,
		);
		expect(agents).toContain(
			"- [demo](.agents/skills/demo/SKILL.md): Demo skill. Use when testing.\n",
		);
		await installSkills(source, app);
		expect(await read("AGENTS.md")).toBe(agents);
	});

	test("--check reports an outdated copy and list, and passes once updated", async () => {
		await installSkills(source, app);
		await writeFile(join(source, "demo", "SKILL.md"), skillMd("v2"));
		const before = await read(".agents/skills/demo/SKILL.md");
		expect((await installSkills(source, app, { check: true })).stale).toEqual(["demo"]);
		expect(await read(".agents/skills/demo/SKILL.md")).toBe(before);
		await installSkills(source, app);
		expect(await read(".agents/skills/demo/SKILL.md")).toBe(skillMd("v2"));
		expect((await installSkills(source, app, { check: true })).stale).toEqual([]);
		await writeFile(join(app, "AGENTS.md"), "# App\n");
		expect((await installSkills(source, app, { check: true })).stale).toEqual(["AGENTS.md"]);
	});

	test("leaves the app's own skills alone and removes copies the package no longer ships", async () => {
		await mkdir(join(app, ".agents/skills/demo"), { recursive: true });
		await writeFile(join(app, ".agents/skills/demo/SKILL.md"), "mine");
		await mkdir(join(app, ".agents/skills/old"), { recursive: true });
		await writeFile(join(app, ".agents/skills/old/.installed-by-tbtop-admin-skills"), "");
		const run = await installSkills(source, app, { agents: "" });
		expect(await read(".agents/skills/demo/SKILL.md")).toBe("mine");
		expect(run.log.some((line) => line.includes("the app's own skill"))).toBe(true);
		expect(await present(".agents/skills/old")).toBe(false);
		expect(await present("AGENTS.md")).toBe(false);
	});

	test("does not list a same-named skill of the app's own, and an empty dir is the default", async () => {
		await mkdir(join(app, ".agents/skills/demo"), { recursive: true });
		await writeFile(join(app, ".agents/skills/demo/SKILL.md"), "mine");
		await installSkills(source, app, { dir: "" });
		expect(await read("AGENTS.md")).not.toContain("demo/SKILL.md");
		expect(await present("demo")).toBe(false);
	});

	test("refuses a package without skills before touching the app", async () => {
		await mkdir(join(app, ".agents/skills/old"), { recursive: true });
		await writeFile(join(app, ".agents/skills/old/.installed-by-tbtop-admin-skills"), "");
		await expect(installSkills(join(root, "missing"), app)).rejects.toThrow(
			"install is incomplete",
		);
		expect(await present(".agents/skills/old")).toBe(true);
	});

	test("creates the folder of a custom agents file", async () => {
		await installSkills(source, app, { agents: "docs/AGENTS.md" });
		expect(await read("docs/AGENTS.md")).toContain("demo/SKILL.md");
	});

	test("leaves a file in the way of a skill folder alone", async () => {
		await mkdir(join(app, ".agents/skills"), { recursive: true });
		await writeFile(join(app, ".agents/skills/demo"), "a file");
		await installSkills(source, app);
		expect(await read(".agents/skills/demo")).toBe("a file");
	});

	test("refuses an AGENTS.md block without its end marker", async () => {
		await writeFile(join(app, "AGENTS.md"), "<!-- BEGIN tbtop-admin skills: broken\n");
		await expect(installSkills(source, app)).rejects.toThrow("no end marker");
	});
});
