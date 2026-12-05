import { fileURLToPath, URL } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// The prebuilt client the Go admin embeds (packages/go/admin/client/bundle):
// `bun run build:standalone`. Asset URLs are relative, so the bundle loads
// from wherever the panel serves it (/vendor/tbtop-admin/).
const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));

export default defineConfig({
	root: here("."),
	base: "./",
	plugins: [react(), tailwindcss()],
	build: {
		outDir: here("../../go/admin/client/bundle"),
		emptyOutDir: true,
		manifest: true,
		sourcemap: false,
		rollupOptions: { input: here("app.tsx") },
	},
});
