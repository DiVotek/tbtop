// Public text is English-only (the repo is open source). Non-Latin letters are
// allowed where they are the feature: i18n fixtures, seed data, locale files,
// and the few source files listed below with the reason they need them.
import { $ } from "bun";

const DATA_PATH =
	/(^|\/)(tests?|__tests__|fixtures?|seeders|factories|lang|locales?|i18n)\/|\.test\.tsx?$|_test\.go$|Test(Case)?\.php$/;
const BINARY = /\.(png|jpe?g|gif|webp|ico|svg|woff2?|ttf|lock|lockb|sqlite)$/;
// Build output committed for go:embed: minified dependencies, not our text.
const BUILT = /^packages\/(go\/admin|rust)\/client\/bundle(\/|$)/;

const ALLOWED: Record<string, string> = {
	"packages/client/src/fields/slugify.ts": "transliteration table",
	"packages/client/src/fields/dateTyping.ts": "example of locale-formatted date output",
	"packages/client/src/fields/dateValue.ts": "example of locale-formatted date output",
	"packages/client/src/structure/keybinding.ts": "example of a non-Latin keyboard layout",
	"packages/php/src/Dsl/Concerns/HasLocalePlaceholder.php": "translatable locale-map example",
	"packages/node/src/dsl/fields/strings.ts": "translatable locale-map example",
	"docs/ai/api/fields.md": "generated from the HasLocalePlaceholder docblock",
	"packages/go/admin/fields_text.go": "translatable locale-map example",
	"packages/go/admin/panel.go": "translated block label example",
	".claude/skills/smoke/SKILL.md": "maintainer's trigger phrases",
};

const NON_LATIN_LETTER = /(?=\p{L})\P{Script=Latin}/u;

const files = (await $`git ls-files`.text())
	.split("\n")
	.filter((f) => f && !DATA_PATH.test(f) && !BINARY.test(f) && !BUILT.test(f) && !(f in ALLOWED));

const offenders: string[] = [];
for (const file of files) {
	const text = await Bun.file(file).text();
	// A NUL byte means binary (git uses the same test).
	if (text.includes("\0")) {
		continue;
	}
	// Rust keeps unit tests inline: everything after #[cfg(test)] is test data.
	const testStart = file.endsWith(".rs") ? text.indexOf("#[cfg(test)]") : -1;
	const lines = (testStart === -1 ? text : text.slice(0, testStart)).split("\n");
	lines.forEach((line, i) => {
		if (NON_LATIN_LETTER.test(line)) {
			offenders.push(`${file}:${i + 1}: ${line.trim().slice(0, 120)}`);
		}
	});
}

if (offenders.length > 0) {
	console.error(offenders.join("\n"));
	console.error(
		"\nNon-Latin text outside i18n data. Translate it to English, move it to a fixture/lang file, or add the file to ALLOWED in scripts/check-english.ts with the reason.",
	);
	process.exit(1);
}
