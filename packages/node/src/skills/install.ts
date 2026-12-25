import { mkdir, readdir, readFile, rm, stat, writeFile } from "node:fs/promises";
import { dirname, join, relative } from "node:path";

/** A folder the installer wrote carries this file; one without it is the app's own skill. */
export const SKILL_MARKER = ".installed-by-tbtop-admin-skills";
const MARKER_TEXT =
	"Written by npx tbtop-admin skills from the installed @tbtop/admin.\nRerun it after an upgrade; edits here are replaced.\n";

export type SkillState = "missing" | "outdated" | "current" | "own";

async function isDir(path: string): Promise<boolean> {
	return stat(path).then(
		(s) => s.isDirectory(),
		() => false,
	);
}

async function exists(path: string): Promise<boolean> {
	return stat(path).then(
		() => true,
		() => false,
	);
}

/** The skills under `source`: name => folder, sorted by name. */
export async function shippedSkills(source: string): Promise<Record<string, string>> {
	if (!(await isDir(source))) {
		return {};
	}
	const out: Record<string, string> = {};
	for (const name of (await readdir(source)).sort()) {
		if (await exists(join(source, name, "SKILL.md"))) {
			out[name] = join(source, name);
		}
	}
	return out;
}

/** Every file under `dir`: relative path (forward slashes) => contents, sorted. */
async function contents(dir: string): Promise<Map<string, string>> {
	const entries = await readdir(dir, { recursive: true, withFileTypes: true });
	const files = entries
		.filter((e) => e.isFile())
		.map((e) => relative(dir, join(e.parentPath, e.name)).replaceAll("\\", "/"))
		.sort();
	const out = new Map<string, string>();
	for (const file of files) {
		out.set(file, await readFile(join(dir, file), "utf8"));
	}
	return out;
}

function sameContents(a: Map<string, string>, b: Map<string, string>): boolean {
	return a.size === b.size && [...a].every(([k, v]) => b.get(k) === v);
}

export async function skillState(from: string, target: string): Promise<SkillState> {
	if (!(await isDir(target))) {
		return (await exists(target)) ? "own" : "missing";
	}
	if (!(await exists(join(target, SKILL_MARKER)))) {
		return "own";
	}
	const installed = await contents(target);
	installed.delete(SKILL_MARKER);
	return sameContents(installed, await contents(from)) ? "current" : "outdated";
}

export async function writeSkill(from: string, target: string): Promise<void> {
	await rm(target, { recursive: true, force: true });
	await mkdir(target, { recursive: true });
	await writeFile(join(target, SKILL_MARKER), MARKER_TEXT);
	for (const [file, body] of await contents(from)) {
		await mkdir(dirname(join(target, file)), { recursive: true });
		await writeFile(join(target, file), body);
	}
}

/** Marked folders in `dir` that the package no longer ships. */
export async function staleSkills(dir: string, shipped: string[]): Promise<string[]> {
	if (!(await isDir(dir))) {
		return [];
	}
	const stale: string[] = [];
	for (const name of (await readdir(dir)).sort()) {
		if (!shipped.includes(name) && (await exists(join(dir, name, SKILL_MARKER)))) {
			stale.push(name);
		}
	}
	return stale;
}
