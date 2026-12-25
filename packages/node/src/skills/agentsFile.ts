/**
 * The block `tbtop-admin skills` keeps in the app's AGENTS.md: one line per
 * installed skill, so an agent sees the skills before it decides to load one.
 * Text outside the markers is the app's own and stays byte for byte.
 */
const MARK = "<!-- BEGIN tbtop-admin skills";
const START = `${MARK}: written from the installed @tbtop/admin; rerun npx tbtop-admin skills after an upgrade -->`;
const END = "<!-- END tbtop-admin skills -->";

/** `links` maps a skill name to its SKILL.md, relative to the agents file. */
export function agentsBlock(
	links: Record<string, string>,
	describe: (name: string) => string,
): string {
	const lines = [
		START,
		"## Skills from @tbtop/admin",
		"",
		"Read the matching skill before you change what it covers: each one matches the package version this app uses.",
		"",
	];
	for (const [name, link] of Object.entries(links)) {
		const text = describe(name);
		lines.push(`- [${name}](${link})${text === "" ? "" : `: ${text}`}`);
	}
	lines.push(END);
	return `${lines.join("\n")}\n`;
}

/** `content` with the block replaced, or appended after a blank line when it has none. */
export function withAgentsBlock(content: string, block: string): string {
	const start = content.indexOf(MARK);
	if (start === -1) {
		if (content === "") {
			return block;
		}
		return `${content.endsWith("\n") ? content : `${content}\n`}\n${block}`;
	}
	const found = content.indexOf(END, start);
	if (found === -1) {
		throw new Error(
			"The tbtop-admin skills block has no end marker; restore it or remove the start marker.",
		);
	}
	let end = found + END.length;
	if (content[end] === "\n") {
		end++;
	}
	return content.slice(0, start) + block + content.slice(end);
}

/** The one-line description from a SKILL.md front matter, or "". */
export function skillDescription(skillMd: string): string {
	const front = /^---\r?\n([\s\S]*?)\r?\n---/.exec(skillMd);
	const line = front ? /^description:[ \t]*(.*)$/m.exec(front[1] ?? "") : null;
	return (line?.[1] ?? "").trim().replaceAll(/^["']|["']$/g, "");
}
