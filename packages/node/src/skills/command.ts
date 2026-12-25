import { mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { dirname, join, relative, resolve } from "node:path";
import { agentsBlock, skillDescription, withAgentsBlock } from "./agentsFile";
import { SKILL_MARKER, shippedSkills, skillState, staleSkills, writeSkill } from "./install";

export interface SkillsOptions {
	/** Write nothing; fail when a skill or the AGENTS.md list is missing or out of date (for CI). */
	check?: boolean;
	/** The skills folder, relative to `cwd`. Default `.agents/skills`. */
	dir?: string;
	/** The agents file that lists the skills, relative to `cwd`; "" leaves it alone. Default `AGENTS.md`. */
	agents?: string;
}

export interface SkillsRun {
	/** The paths that are out of date; with `check` this is the failure. */
	stale: string[];
	/** One line per change or warning, for the terminal. */
	log: string[];
}

/**
 * Installs the agent skills `source` holds into `cwd` and lists them in its
 * AGENTS.md, matched to the installed package. A folder without the marker is
 * the app's own skill and is never changed.
 */
export async function installSkills(
	source: string,
	cwd: string,
	opts: SkillsOptions = {},
): Promise<SkillsRun> {
	const dir = resolve(cwd, opts.dir || ".agents/skills");
	const skills = await shippedSkills(source);
	if (Object.keys(skills).length === 0) {
		throw new Error(`No skills in ${source}: the @tbtop/admin install is incomplete.`);
	}
	const run: SkillsRun = { stale: [], log: [] };
	const listed: Record<string, string> = {};
	for (const [name, from] of Object.entries(skills)) {
		if (await syncSkill({ name, from, target: join(dir, name) }, { opts, run })) {
			listed[name] = from;
		}
	}
	for (const name of await staleSkills(dir, Object.keys(skills))) {
		if (opts.check) {
			run.stale.push(name);
			continue;
		}
		await rm(join(dir, name), { recursive: true, force: true });
		run.log.push(`Removed ${join(dir, name)}: the package no longer ships it.`);
	}
	await syncAgentsFile(listed, dir, { cwd, opts, run });
	run.stale.sort();
	return run;
}

interface Step {
	opts: SkillsOptions;
	run: SkillsRun;
}

async function syncSkill(
	{ name, from, target }: { name: string; from: string; target: string },
	{ opts, run }: Step,
): Promise<boolean> {
	const state = await skillState(from, target);
	if (state === "own") {
		run.log.push(
			`${target} is the app's own skill (no ${SKILL_MARKER}): left as it is and not listed.`,
		);
		return false;
	}
	if (state !== "current" && opts.check) {
		run.stale.push(name);
	} else if (state !== "current") {
		await writeSkill(from, target);
		run.log.push(`${state === "missing" ? "Installed" : "Updated"} ${target}`);
	}
	return true;
}

async function syncAgentsFile(
	skills: Record<string, string>,
	dir: string,
	{ cwd, opts, run }: Step & { cwd: string },
): Promise<void> {
	const option = opts.agents ?? "AGENTS.md";
	if (option === "") {
		return;
	}
	const path = resolve(cwd, option);
	const links: Record<string, string> = {};
	const descriptions: Record<string, string> = {};
	for (const [name, from] of Object.entries(skills)) {
		links[name] = relative(dirname(path), join(dir, name, "SKILL.md")).replaceAll("\\", "/");
		descriptions[name] = skillDescription(await readFile(join(from, "SKILL.md"), "utf8"));
	}
	const current = await readFile(path, "utf8").catch(() => "");
	const next = withAgentsBlock(
		current,
		agentsBlock(links, (name) => descriptions[name] ?? ""),
	);
	if (next === current) {
		return;
	}
	if (opts.check) {
		run.stale.push(option);
		return;
	}
	await mkdir(dirname(path), { recursive: true });
	await writeFile(path, next);
	run.log.push(`Updated the skills list in ${option}`);
}
