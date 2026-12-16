// Kept for builds that import the helper from a tbtop checkout; published as
// @tbtop/inertia-admin/vite (src/vite/index.ts). There, adminCss defaults to
// the stylesheet the package ships; here it is this checkout's Go bundle.
import { fileURLToPath, URL } from "node:url";
import {
	adminPluginCss as fromPackage,
	adminPlugin as pluginFromPackage,
} from "../src/vite/index.ts";

const adminBundle = fileURLToPath(new URL("../../go/admin/client/bundle", import.meta.url));

/** @param {{ adminBundle?: string }} [options] */
export function adminPluginCss(options = {}) {
	return fromPackage({ adminCss: options.adminBundle ?? adminBundle });
}

/** @param {{ adminCss?: string }} [options] */
export function adminPlugin(options = {}) {
	return pluginFromPackage({ adminCss: options.adminCss ?? adminBundle });
}
