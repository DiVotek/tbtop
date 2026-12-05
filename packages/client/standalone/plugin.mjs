// Vite helper for an admin plugin built on top of the prebuilt client
// (Panel.ClientPlugins in packages/go): adminPluginCss drops from the
// plugin's stylesheets every rule the admin's stylesheet already has. Two
// stylesheets with the same utility break Tailwind's order: the plugin's
// `.flex`, loaded after the admin's `md:hidden`, would win over it.
//
//	import { adminPluginCss } from "<tbtop>/packages/client/standalone/plugin.mjs";
//	plugins: [react(), tailwindcss(), adminPluginCss()]
import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath, URL } from "node:url";
import postcss from "postcss";

const defaultBundle = fileURLToPath(new URL("../../go/admin/client/bundle", import.meta.url));

/** The admin client's stylesheets, from its build's manifest. */
function adminStylesheets(bundle) {
	if (!existsSync(`${bundle}/.vite/manifest.json`)) {
		throw new Error(
			`adminPluginCss: no admin client build at ${bundle}: pass adminBundle, the packages/go/admin/client/bundle of the tbtop commit you build against`,
		);
	}
	const manifest = JSON.parse(readFileSync(`${bundle}/.vite/manifest.json`, "utf8"));
	const files = Object.values(manifest).flatMap((chunk) => chunk.css ?? []);
	if (files.length === 0) {
		throw new Error(`adminPluginCss: ${bundle} has no stylesheet`);
	}

	return files.map((file) => readFileSync(`${bundle}/${file}`, "utf8"));
}

/**
 * A rule's selector with the at-rules and rules around it, so `md:hidden` in a
 * media query differs from the same selector outside. Declarations are left
 * out: one class is one utility in both builds, minified apart.
 */
function ruleKey(rule, selector) {
	let key = selector;
	for (let parent = rule.parent; parent && parent.type !== "root"; parent = parent.parent) {
		key = `${parent.type === "atrule" ? `@${parent.name} ${parent.params.replaceAll(" ", "")}` : parent.selector}{${key}}`;
	}

	return key;
}

function dropEmpty(root) {
	root.walkAtRules((atRule) => {
		if (atRule.nodes && atRule.nodes.length === 0) {
			atRule.remove();
		}
	});
}

/** @param {{ adminBundle?: string }} [options] the admin client's build; default the one next to this file */
export function adminPluginCss(options = {}) {
	const admin = new Set();
	for (const css of adminStylesheets(options.adminBundle ?? defaultBundle)) {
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
