import { fileURLToPath, URL } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// The real React client, read from the tbtop checkout (as apps/demo and apps/node-demo do).
const clientSrc = (path: string) =>
	fileURLToPath(new URL(`../../packages/client/src/${path}`, import.meta.url));
const local = (path: string) => fileURLToPath(new URL(`./${path}`, import.meta.url));

export default defineConfig(({ command }) => ({
	base: command === "build" ? "/build/" : "/",
	plugins: [react(), tailwindcss()],
	server: {
		port: 5174,
		strictPort: true,
		cors: { origin: /^http:\/\/(localhost|127\.0\.0\.1):8000$/ },
		origin: "http://localhost:5174",
	},
	build: {
		manifest: true,
		outDir: "public/build",
		rollupOptions: { input: "src/client.tsx" },
	},
	resolve: {
		dedupe: ["react", "react-dom", "@inertiajs/react", "@inertiajs/core"],
		alias: [
			{ find: "@tbtop/inertia-admin/styles.css", replacement: clientSrc("styles.css") },
			{ find: "@tbtop/inertia-admin", replacement: clientSrc("index.ts") },
			{ find: /^tailwindcss$/, replacement: local("node_modules/tailwindcss/index.css") },
		],
	},
	optimizeDeps: { exclude: ["@tbtop/inertia-admin"] },
}));
