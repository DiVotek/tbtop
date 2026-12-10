// Ships the CSS raw — it's Tailwind v4 source (@import "tailwindcss"), the
// consumer compiles it through their own pipeline. Entries (styles.css,
// styles/<name>.css) and the files they import keep their relative layout;
// core.css gets its @source glob pointed at the shipped .js next to it.
import { mkdir } from "node:fs/promises";
import { dirname } from "node:path";
import { Glob } from "bun";

const src = `${import.meta.dir}/../src`;
const out = `${import.meta.dir}/../dist`;
const files = [
	"core.css",
	"theme.css",
	"plugin.css",
	"styles.css",
	...new Glob("styles/*.css").scanSync(src),
	...new Glob("ui/presets/*.css").scanSync(src),
];

for (const file of files) {
	const css = await Bun.file(`${src}/${file}`).text();
	const shipped =
		file === "core.css"
			? css.replace('@source "./**/*.{ts,tsx}";', '@source "./**/*.{js,ts,tsx}";')
			: css;
	if (file === "core.css" && shipped === css) {
		throw new Error(
			'core.css no longer has @source "./**/*.{ts,tsx}"; dist would not scan its JS',
		);
	}
	await mkdir(dirname(`${out}/${file}`), { recursive: true });
	await Bun.write(`${out}/${file}`, shipped);
}

// The prebuilt client's stylesheet, for @tbtop/inertia-admin/vite's
// adminPluginCss: a plugin drops the rules this stylesheet already has. It
// exists on a branch with the Go admin (packages/go/admin/client/bundle).
const bundle = `${import.meta.dir}/../../go/admin/client/bundle`;
const manifest = Bun.file(`${bundle}/.vite/manifest.json`);
if (await manifest.exists()) {
	const chunks = Object.values((await manifest.json()) as Record<string, { css?: string[] }>);
	const sheets = chunks.flatMap((chunk) => chunk.css ?? []);
	const css = await Promise.all(sheets.map((file) => Bun.file(`${bundle}/${file}`).text()));
	await mkdir(`${out}/standalone`, { recursive: true });
	await Bun.write(`${out}/standalone/admin.css`, css.join("\n"));
}
