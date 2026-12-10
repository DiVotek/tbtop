// Vite helper for an admin plugin: a field client or block built on its own
// and loaded on top of a prebuilt admin client (Panel.ClientPlugins in the Go
// admin). One call sets up the build the panel loads:
//
//	import { adminPlugin } from "@tbtop/inertia-admin/vite";
//	export default defineConfig({
//		plugins: [react(), tailwindcss(), adminPlugin()],
//		build: { rollupOptions: { input: "rating.tsx" } },
//	});
//
// It makes the modules the admin shares external (one React, one Inertia, one
// field and block registry), sets base "./" and the manifest the panel reads,
// and drops from the plugin's CSS every rule the admin's stylesheet already
// has (see adminPluginCss).
import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import postcss, { type Root, type Rule } from "postcss";
import type { Plugin } from "vite";

/** The modules a plugin imports from the loaded admin client, by its import map. */
export const ADMIN_SHARED_MODULES = [
	"react",
	"react-dom",
	"react-dom/client",
	"react/jsx-runtime",
	"@inertiajs/react",
	"@tbtop/inertia-admin",
] as const;

export interface AdminPluginOptions {
	/**
	 * The admin client's stylesheet, or its build folder (with
	 * .vite/manifest.json), to drop duplicated rules against. Default: the
	 * stylesheet of the prebuilt client this package version ships.
	 */
	adminCss?: string;
}

/** The plugin build: shared modules external, base "./", a manifest, and adminPluginCss. */
export function adminPlugin(options: AdminPluginOptions = {}): Plugin[] {
	const config: Plugin = {
		name: "tbtop-admin-plugin",
		config: (user) => {
			const external = user.build?.rollupOptions?.external;
			if (external !== undefined && !Array.isArray(external)) {
				throw new Error(
					"adminPlugin: build.rollupOptions.external must be a list, so the admin's shared modules can join it",
				);
			}

			return {
				base: "./",
				build: {
					manifest: true,
					rollupOptions: {
						external: [...(external ?? []), ...ADMIN_SHARED_MODULES],
					},
				},
			};
		},
	};

	return [config, adminPluginCss(options)];
}

const bundledCss = fileURLToPath(new URL("../standalone/admin.css", import.meta.url));

/** The admin client's stylesheets: one file, or every stylesheet a build's manifest names. */
function adminStylesheets(path: string): string[] {
	if (!existsSync(path)) {
		throw new Error(
			`adminPluginCss: no admin stylesheet at ${path}: pass adminCss, the stylesheet or build folder of the admin client the plugin loads on`,
		);
	}
	if (path.endsWith(".css")) {
		return [readFileSync(path, "utf8")];
	}
	const manifestPath = `${path}/.vite/manifest.json`;
	if (!existsSync(manifestPath)) {
		throw new Error(`adminPluginCss: ${path} is neither a stylesheet nor a Vite build`);
	}
	const manifest = JSON.parse(readFileSync(manifestPath, "utf8")) as Record<
		string,
		{ css?: string[] }
	>;
	const files = Object.values(manifest).flatMap((chunk) => chunk.css ?? []);
	if (files.length === 0) {
		throw new Error(`adminPluginCss: ${path} has no stylesheet`);
	}

	return files.map((file) => readFileSync(`${path}/${file}`, "utf8"));
}

/**
 * A rule's selector with the at-rules and rules around it, so `md:hidden` in a
 * media query differs from the same selector outside. Declarations are left
 * out: one class is one utility in both builds, minified apart.
 */
function ruleKey(rule: Rule, selector: string): string {
	let key = selector;
	for (let parent = rule.parent; parent && parent.type !== "root"; parent = parent.parent) {
		const node = parent as Rule & { name?: string; params?: string };
		const head =
			parent.type === "atrule"
				? `@${node.name} ${node.params?.replaceAll(" ", "")}`
				: node.selector;
		key = `${head}{${key}}`;
	}

	return key;
}

function dropEmpty(root: Root): void {
	root.walkAtRules((atRule) => {
		if (atRule.nodes && atRule.nodes.length === 0) {
			atRule.remove();
		}
	});
}

/**
 * Drops from the plugin's stylesheets every rule the admin's stylesheet already
 * has. Two stylesheets with the same utility break Tailwind's order: the
 * plugin's `.flex`, loaded after the admin's `md:hidden`, would win over it.
 */
export function adminPluginCss(options: AdminPluginOptions = {}): Plugin {
	const admin = new Set<string>();
	for (const css of adminStylesheets(options.adminCss ?? bundledCss)) {
		postcss.parse(css).walkRules((rule) => {
			for (const selector of rule.selectors) {
				admin.add(ruleKey(rule, selector));
			}
		});
	}

	return {
		name: "tbtop-admin-plugin-css",
		enforce: "post",
		generateBundle(_, bundle) {
			for (const asset of Object.values(bundle)) {
				if (asset.type !== "asset" || !asset.fileName.endsWith(".css")) {
					continue;
				}
				const root = postcss.parse(String(asset.source));
				root.walkRules((rule) => {
					// The admin's build merges rules (`.a,.b{…}`): compare one selector at a time.
					const own = rule.selectors.filter(
						(selector) => !admin.has(ruleKey(rule, selector)),
					);
					if (own.length === 0) {
						rule.remove();
					} else if (own.length < rule.selectors.length) {
						rule.selectors = own;
					}
				});
				for (let i = 0; i < 3; i++) {
					dropEmpty(root);
				}
				asset.source = root.toString();
			}
		},
	};
}
