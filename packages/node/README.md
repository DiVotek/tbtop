# @tbtop/admin for Bun and Node.js

[![npm](https://img.shields.io/npm/v/@tbtop/admin.svg)](https://www.npmjs.com/package/@tbtop/admin)

> Part of [Tabletop](https://github.com/DiVotek/tbtop): the same admin DSL and React client in
> [PHP](https://github.com/DiVotek/tbtop/tree/main/packages/php),
> [Go](https://github.com/DiVotek/tbtop/tree/main/packages/go),
> [Rust](https://github.com/DiVotek/tbtop/tree/main/packages/rust) and Node.js.
> Released in lockstep with `tbtop/admin`.

## Install

```bash
npm install @tbtop/admin @tbtop/inertia-admin @inertiajs/react react react-dom
```

Node 22+, Bun or Cloudflare Workers. A first page and the handler: [Getting started](docs/getting-started.md).

The tbtop admin server on Bun/Node. You write each admin page in TypeScript,
with the same builders as the PHP DSL, the same wire grammar (`packages/contracts`)
and the same React client (`packages/client`) on the real `@inertiajs/react`. Published to npm in lockstep with `@tbtop/inertia-admin`. Host guide:
[`docs/`](docs/README.md).

## What exists

- **DSL**: every PHP builder and method (`src/dsl`), same names. Gated by a
  byte-equal port of `kitchen-sink.json` and a method-parity test against
  `docs/ai/api`.
- **Inertia server protocol** (`src/server/inertia`), host-agnostic: the page
  object (HTML on first load, JSON on a visit), asset version 409, partial
  reloads, 303 redirects, `Inertia::location`, flash and the errors bag through
  the session. `rootView()` + `viteTags()` stand in for Blade's `@inertia` / `@vite`.
- **Session**: `SessionStore { get, set, forget, commit? }`, the only view of the
  host's session. The default reads the user from `SESSION_USER`; a login page
  puts it there (`admin.session(request)`). `cookieSessions({ secret })` keeps
  it in one AES-GCM cookie (no store, runs on Workers), so logout cannot revoke
  a copied cookie before its `maxAge` (7200 s by default); `memorySessions()` is
  a one-server reference store.
- **i18n**: UI locales switched through the session (`POST {prefix}/locale`),
  bundled `tbtop-admin::admin` strings (`lang/*.json`, generated from the PHP
  lang files by `bun run sync:lang`), host strings and validation templates
  per locale.
- **Uploads**: the `upload` field over a `Disk` interface (`memoryDisk`,
  `localDisk` from `/local-disk`, `r2Disk`). The type is sniffed from the
  content, SVG is cleaned by the built-in sanitizer (or the host's), `sharpImages` (`/sharp`)
  converts, private files stream through signed expiring URLs, and a submit
  may only claim paths issued to its session.
- **Media library**: `mediaLibraryPage()`, the `media` field and the
  `{prefix}/api/media` API, with folders, variants (`sharpMedia`), URL import
  behind an SSRF guard, regenerate and `kyselyMedia()` on Laravel's
  `tbtop_media` tables: [Media library](docs/media.md).
- **Auth pages** (`auth`): login with remember me, password reset, profile,
  email verification and TOTP two-factor sign-in, as PHP's `admin:install --auth --2fa`,
  over the host's users store (`kyselyUsers` on Laravel's table) and hasher.
- **Notifications**: `Notification` / `NotificationAction` builders, the bell's
  API under `{prefix}/api/notifications`, `memoryNotifications()` and
  `kyselyNotifications()` on Laravel's `notifications` table.
- **Endpoints** (`routes/admin.php`), as one Web `fetch`
  handler: `createAdmin().handle(request)` answers pages, endpoints and
  `POST {prefix}/logout` and `/locale`, and returns `null` for URLs it does not own.
- **Validation**: Laravel rules and messages; unknown rules throw. The host
  supplies `unique` / `exists` as `hostRules`.
- **Data**: the ORM is the host's. Tables and relations go through a
  `QueryDriver`; `/kysely` (driver, `kyselyRules` for `unique`/`exists`,
  notifications) and `/memory` ship.
- **Panel**: the `tbtop` shared prop as PHP sends it. Sidebar navigation from
  `page.nav` (groups, sections, nesting via `nav.parent`, gated by
  `authorize`), `navigationGroups` / `navigationItems` / `userMenuItems`,
  breadcrumbs, the shell as a `ChromeDef` in the DSL, the ⌘K palette, the
  four navigation layouts and appearance. A 404 under the prefix renders the
  `admin/error` page in the shell. `createPanels([...])` serves several panels
  from one handler.
- **MCP**: `mcp: { authenticate }` exposes the panel to agents at
  `POST {prefix}/mcp` (stateless streamable HTTP, JSON-RPC) with the PHP
  server's three tools: `search`, `query`, `execute`. The agent acts as the
  user `authenticate` returns from its token, with that user's gates and
  validation; the session gate does not run, Origin is checked. `mcp: false`
  on a page, `.mcp(false)` on an action hide them.
- **Runtimes**: Bun, Node, and Cloudflare Workers (`bun run check:workers` runs
  the core in workerd; CI does too).

```bash
bun install && bun test && bunx tsc --noEmit
bun run check:package   # build dist, publint, attw, install the tarball under Node
```

## Host

`apps/node-demo` is the whole host: `server.ts` is `Bun.serve` around
`admin.handle`, `src/client.tsx` is the same `createInertiaApp` boot as
`apps/demo`. Any Web-standard server (Hono, Elysia, a Start server entry)
mounts the handler the same way.

```bash
cd ../client && bun install           # the demo compiles the client from source
cd ../node && bun install             # and reads this package from source (tsconfig paths)
cd ../../apps/node-demo && bun install
bun run dev                            # Vite on :5173, the server on :3000
bun run build && bun run start         # production on Bun
```

Sign in at `/admin/login` with any email: the demo's login page trusts it.

An agent reaches a panel with `mcp` set like this (the token check is the
host's; repeat the panel's role checks there):

```ts
createAdmin({
	// ...
	mcp: {
		authenticate: async (request) => {
			const [scheme, token] = (request.headers.get("authorization") ?? "").split(" ");
			return scheme === "Bearer" && token ? users.byToken(token) : null;
		},
		allowedOrigins: ["https://admin.example.com"],
	},
});
```

Without `allowedOrigins` every browser origin is refused; a client that sends
no `Origin` (a desktop agent, a CLI) goes on to `authenticate`.
