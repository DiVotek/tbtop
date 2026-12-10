import { createRequire } from "node:module";
import { fileURLToPath, URL } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig, type Plugin } from "vite";

// The prebuilt client the Go admin embeds (packages/go/admin/client/bundle):
// `bun run build:standalone`. Asset URLs are relative, so the bundle loads
// from wherever the panel serves it (/vendor/tbtop-admin/).
const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));
const require = createRequire(import.meta.url);

// The modules a plugin imports from the loaded admin instead of bundling its
// own copy: one React, one Inertia, one block and field registry. Each is an
// entry of its own, and importmap.json maps its name to the entry's file for
// the root view's import map.
const shared: Record<string, string> = {
	react: "cjs",
	"react-dom": "cjs",
	"react-dom/client": "cjs",
	"react/jsx-runtime": "cjs",
	"@inertiajs/react": "esm",
	"@tbtop/inertia-admin": here("../src/index.ts"),
};
const prefix = "tbtop-shared:";

function sharedModule(name: string): string {
	const kind = shared[name];
	if (kind === "esm") {
		return `export * from ${JSON.stringify(name)};`;
	}
	if (kind !== "cjs") {
		return `export * from ${JSON.stringify(kind)};`;
	}
	const names = Object.keys(require(name)).filter(
		(key) => key !== "default" && /^[A-Za-z_$][\w$]*$/.test(key),
	);

	return [
		`import * as ns from ${JSON.stringify(name)};`,
		"const mod = ns.default ?? ns;",
		"export default mod;",
		`export const { ${names.join(", ")} } = mod;`,
	].join("\n");
}

function sharedModules(): Plugin {
	return {
		name: "tbtop-shared-modules",
		resolveId: (id) => (id.startsWith(prefix) ? `\0${id}` : null),
		load: (id) =>
			id.startsWith(`\0${prefix}`) ? sharedModule(id.slice(prefix.length + 1)) : null,
		generateBundle(_, bundle) {
			const imports: Record<string, string> = {};
			for (const chunk of Object.values(bundle)) {
				const facade = chunk.type === "chunk" ? chunk.facadeModuleId : null;
				if (facade?.startsWith(`\0${prefix}`)) {
					imports[facade.slice(prefix.length + 1)] = chunk.fileName;
				}
			}
			this.emitFile({
				type: "asset",
				fileName: "importmap.json",
				source: `${JSON.stringify({ imports }, null, "\t")}\n`,
			});
		},
	};
}

const input: Record<string, string> = { app: here("app.tsx") };
for (const name of Object.keys(shared)) {
	input[`shared-${name.replaceAll(/[@/]/g, "-").replace(/^-/, "")}`] = `${prefix}${name}`;
}

export default defineConfig({
	root: here("."),
	base: "./",
	plugins: [react(), tailwindcss(), sharedModules()],
	build: {
		outDir: here("../../go/admin/client/bundle"),
		emptyOutDir: true,
		manifest: true,
		sourcemap: false,
		rollupOptions: { input, preserveEntrySignatures: "strict" },
	},
});
