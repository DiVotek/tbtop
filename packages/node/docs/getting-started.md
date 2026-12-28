# Getting started

## Install

```bash
npm install @tbtop/admin @tbtop/inertia-admin @inertiajs/react react react-dom
```

Keep `@tbtop/admin` and `@tbtop/inertia-admin` on the same version. To try
unreleased changes, build the package from this repo and install the tarball:

```bash
cd packages/node && bun install && bun run build && npm pack
cd /path/to/app && npm install /path/to/tbtop/packages/node/tbtop-admin-*.tgz
```

The package is ESM only and needs Node 22+, Bun or Cloudflare Workers
(`nodejs_compat`). Entry points:

| Import | What |
|---|---|
| `@tbtop/admin` | DSL, `createAdmin`, `createPanels`, sessions, Inertia helpers, `memoryDisk`, `r2Disk` |
| `@tbtop/admin/kysely` | `kyselyDriver`, `kyselyRules`, `kyselyNotifications` (peer: `kysely`) |
| `@tbtop/admin/memory` | `memoryDriver`, `memoryQuery` for tests and prototypes |
| `@tbtop/admin/local-disk` | `localDisk(root, baseUrl)`, uploads on the filesystem (Node and Bun) |
| `@tbtop/admin/sharp` | `sharpImages(sharp)`, image conversion; the host installs `sharp` |

## Define pages and the panel

A page is a plain object. `path` is relative to the panel prefix and takes
`$param` segments. `view` runs on every request with a fresh `S`.

```ts
import { Column, createAdmin, definePage, rootView, viteTags } from "@tbtop/admin";
import { kyselyDriver } from "@tbtop/admin/kysely";

const posts = definePage({
	path: "posts",
	title: "Posts",
	nav: { group: "Content", label: "Posts", icon: "file-text" },
	view: (s) =>
		s.table("posts")
			.columns([Column.make("title").sortable().searchable()])
			.query(() => db.selectFrom("posts").selectAll()),
});

export const admin = createAdmin({
	prefix: "/admin",
	pages: [posts, login],
	driver: kyselyDriver(db),
	loginPath: "/admin/login",
	rootView: rootView({ head: viteTags({ entry: "src/client.tsx", devServer: "http://localhost:5173" }) }),
});
```

In production pass the Vite manifest instead of `devServer`
(`viteTags({ entry, manifest })`) and set `version` to the build id, so open
tabs reload after a deploy.

## Mount the handler

`admin.handle(request)` is a Web `fetch` handler. It answers every URL under the
prefix and returns `null` for the rest.

```ts
// Bun
Bun.serve({ fetch: async (req) => (await admin.handle(req)) ?? new Response("Not found", { status: 404 }) });

// Hono
app.all("/admin/*", async (c) => (await admin.handle(c.req.raw)) ?? c.notFound());

// Cloudflare Workers
export default { fetch: async (req: Request) => (await admin.handle(req)) ?? new Response(null, { status: 404 }) };
```

On Node without a Web server, use any adapter that turns `IncomingMessage`
into a `Request` (Hono's `@hono/node-server`, for example).

## Boot the client

The client is the same React app the PHP package uses. Its `styles.css` is
Tailwind v4 source, not built CSS, so the app's Vite build compiles it: without
`@tailwindcss/vite` the panel renders as unstyled text.

```bash
npm install -D vite @vitejs/plugin-react tailwindcss @tailwindcss/vite
```

```ts
// vite.config.ts
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
	base: "/build/", // viteTags() links the built files under /build/ by default
	plugins: [react(), tailwindcss()],
	resolve: { dedupe: ["react", "react-dom", "@inertiajs/react"] },
	// In production viteTags({ entry, manifest }) reads the manifest; serve public/build at /build/.
	build: { manifest: true, outDir: "public/build", rollupOptions: { input: "src/client.tsx" } },
});
```

The entry:

```tsx
import "@tbtop/inertia-admin/styles.css";
import { createInertiaApp } from "@inertiajs/react";
import { AdminErrorPage, AdminPage } from "@tbtop/inertia-admin";
import { createRoot } from "react-dom/client";

void createInertiaApp({
	resolve: (name) => (name === "admin/error" ? AdminErrorPage : AdminPage),
	setup: ({ el, App, props }) => createRoot(el!).render(<App {...props} />),
});
```

## Sign in

`auth` gives the panel the PHP package's auth pages (`admin:install --auth --2fa`):
sign-in with remember me, password reset, profile, email verification and
TOTP two-factor sign-in with recovery codes. The pages, their form and field
names and the session keys are PHP's, so the client is the same.

```ts
import { createAdmin } from "@tbtop/admin";
import { kyselyUsers } from "@tbtop/admin/kysely";

export const admin = createAdmin({
	prefix: "/admin",
	pages: [posts],
	auth: {
		users: kyselyUsers(db), // Laravel's users table, Fortify's 2FA columns
		passwords: { hash: (p) => Bun.password.hash(p), verify: (p, h) => Bun.password.verify(p, h) },
		secret: process.env.APP_KEY, // 32+ chars: signs links, encrypts 2FA secrets
		appUrl: process.env.APP_URL, // origin of mailed links; required with reset or verification
		mail: {
			resetPassword: (user, url) => mailer.send(user.email, "Reset your password", url),
			verifyEmail: (user, url) => mailer.send(user.email, "Verify your email", url),
		},
		clientIp: (request) => server.requestIP(request)?.address, // per-IP throttles
		emailVerification: true, // off by default
		twoFactor: true, // off by default
	},
});
```

| Option | Pages | Default |
|---|---|---|
| `login` | `login`; `POST {prefix}/logout` signs out and cycles the remember token | always |
| `passwordReset` | `forgot-password`, `reset-password/$token` | on when `mail.resetPassword` is set |
| `profile` | `profile`, first in the user menu | on |
| `emailVerification` | `verify-email` + the signed link `verify-email/{id}/{hash}` | off |
| `twoFactor` | `two-factor-challenge`, a section on the profile | off |

`auth` replaces `loginPath` and `user`: the panel reads the signed-in row
from `users` on each request, and the client sees it without `password`,
`remember_token` and the 2FA secrets (`present` changes that).

- **Users**: `AuthUserStore { find, findByEmail, update(id, patch, when?) }`.
  `kyselyUsers(db)` serves Laravel's `users` table; `memoryUsers(rows)` is for
  tests and demos. `update` with a guard is a conditional write, so one TOTP
  step or one recovery code is accepted once even under parallel requests.
- **Hashing** is the host's (`passwords`): bcrypt keeps a table shared with Laravel.
- **Throttles** match PHP: five sign-ins a minute per email and IP, five
  reset requests and failed resets per IP, five codes per user. The default
  `memoryRateLimiter()` is one process; several servers pass a shared `limiter`.
  Without `clientIp` sign-ins and resets are throttled per email only.
- **Sessions**: a password change from the profile or a reset signs every other
  session and remember cookie out (Laravel's AuthenticateSession).
- **Links**: a reset token is signed, not stored (`expires.hmac(user, password hash)`),
  so it expires in `expire` minutes (60) and works once; the verification link is a
  signed URL checked against the signed-in user. Mailed links always use `appUrl`, never the Host header.
- **2FA**: SHA-1, six digits, 30 s, one step of drift, no replay; eight
  recovery codes shown once (flashed in the session, which `cookieSessions` encrypts,
  and dropped on sign-out); the secret and codes are AES-GCM under `secret`
  (not Laravel's `encrypt()`, so 2FA is per stack even on a shared table).
- **Your own view**: each page takes `view(s, core)`, where `core` is that page's
  security core (`authenticate`, `sendLink`, `challenge`, the profile's forms…),
  as PHP's protected methods; `login.afterAuthenticated(user, ctx)` runs once signed in.

Without `auth` the host owns sign-in: a `public: true` page whose form puts the
user into the session (`await (await admin.session(ctx.request)).set(SESSION_USER, user)`),
with `loginPath` pointing at it, or `user: (request, session) => ...` to read your own auth.
A panel without `loginPath` answers guests with 401; `allowGuests: true` opens
it (local tools only).

State-changing requests from another origin are refused (403): the request's
own host and `X-Forwarded-Host` pass, and `trustedOrigins` adds more. This
guards against a browser on another site; a script outside the browser picks
any headers it likes, so it is the session, not this check, that stops it.
Endpoint bodies are read only when sent as `application/json`; file uploads go
to their own endpoint as `multipart/form-data`, and the form then submits the
stored paths as JSON.

`apps/node-demo` in this repo is a complete host on Bun with Vite.

## Agent skills

The package ships an agent skill: a short map of where each part of the DSL
lives in `node_modules/@tbtop/admin` (the source ships too). Install it into the
app and list it in `AGENTS.md`:

```bash
npx tbtop-admin skills            # writes .agents/skills/tbtop-admin and the AGENTS.md block
npx tbtop-admin skills --check    # for CI: fails when the copy is older than the package
```

Rerun it after an upgrade. `--dir=` picks another skills folder; `--agents=`
another agents file, or none when empty. Text outside the block in
`AGENTS.md` and skills folders the command did not write are left alone.
