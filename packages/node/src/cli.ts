#!/usr/bin/env node
import { fileURLToPath } from "node:url";
import { installSkills } from "./skills/command";

const USAGE = `Usage: tbtop-admin skills [--check] [--dir=.agents/skills] [--agents=AGENTS.md]

Writes or updates the agent skills of @tbtop/admin in .agents/skills and lists them in AGENTS.md.
  --check     write nothing; fail when a skill or the list is out of date (for CI)
  --dir=...   the skills folder, relative to the current folder
  --agents=   the agents file that lists the skills; empty leaves it alone`;

function option(args: string[], name: string): string | undefined {
	const arg = args.find((a) => a.startsWith(`--${name}=`));
	return arg?.slice(name.length + 3);
}

async function main(args: string[]): Promise<number> {
	if (args[0] !== "skills" || args.includes("--help")) {
		console.log(USAGE);
		return args[0] === "skills" || args.includes("--help") ? 0 : 1;
	}
	const unknown = args.slice(1).filter((a) => a !== "--check" && !/^--(dir|agents)=/.test(a));
	if (unknown.length > 0) {
		console.error(`Unknown argument: ${unknown.join(" ")}\n\n${USAGE}`);
		return 2;
	}
	const source = fileURLToPath(new URL("../skills", import.meta.url));
	const check = args.includes("--check");
	const run = await installSkills(source, process.cwd(), {
		check,
		dir: option(args, "dir"),
		agents: option(args, "agents"),
	});
	for (const line of run.log) {
		console.log(line);
	}
	if (run.stale.length > 0) {
		console.error(`Out of date: ${run.stale.join(", ")}; run npx tbtop-admin skills.`);
		return 1;
	}
	if (check) {
		console.log("Skills are up to date.");
	}
	return 0;
}

main(process.argv.slice(2)).then(
	(code) => {
		process.exitCode = code;
	},
	(error: unknown) => {
		console.error(error instanceof Error ? error.message : error);
		process.exitCode = 1;
	},
);
