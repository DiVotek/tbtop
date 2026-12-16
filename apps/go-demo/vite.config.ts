import inertia from '@inertiajs/vite';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import laravel from 'laravel-vite-plugin';
import { fileURLToPath, URL } from 'node:url';
import { defineConfig, lazyPlugins } from 'vite-plus';

// The real React client, read from the tbtop checkout (as apps/demo and apps/node-demo do).
const clientSrc = (path: string) => fileURLToPath(new URL(`../../packages/client/src/${path}`, import.meta.url));
const local = (path: string) => fileURLToPath(new URL(`./${path}`, import.meta.url));

export default defineConfig({
    lint: {
        ignorePatterns: ['public/**', 'bootstrap/ssr/**', 'storage/**'],
        options: { denyWarnings: true, typeAware: true, typeCheck: true },
    },
    fmt: {
        printWidth: 120,
        tabWidth: 4,
        singleQuote: true,
        ignorePatterns: ['**/*.md', 'resources/views/**'],
    },
    plugins: lazyPlugins(() => [
        laravel({
            input: ['resources/css/app.css', 'resources/js/app.tsx'],
            refresh: false,
            detectTls: false,
        }),
        inertia(),
        react(),
        tailwindcss(),
    ]),
    resolve: {
        dedupe: ['react', 'react-dom', '@inertiajs/react', '@inertiajs/core'],
        alias: [
            { find: '@tbtop/inertia-admin/styles.css', replacement: clientSrc('styles.css') },
            { find: '@tbtop/inertia-admin', replacement: clientSrc('index.ts') },
            // The client's styles.css is Tailwind source; compile it with this app's Tailwind.
            { find: /^tailwindcss$/, replacement: local('node_modules/tailwindcss/index.css') },
        ],
    },
    optimizeDeps: { exclude: ['@tbtop/inertia-admin'] },
    server: {
        host: 'localhost',
        watch: { ignored: ['**/storage/**'] },
    },
});
