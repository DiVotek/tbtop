<h1 align="center">Tabletop</h1>

<p align="center">
  <b>Laravel admin panel in PHP, Go and Rust. Node.js too.</b><br>
  One DSL, one JSON contract, one React client.
</p>

<p align="center">
  <a href="https://packagist.org/packages/tbtop/admin"><img src="https://img.shields.io/packagist/v/tbtop/admin.svg?label=tbtop%2Fadmin" alt="Packagist"></a>
  <a href="https://pkg.go.dev/github.com/DiVotek/tbtop/packages/go/admin"><img src="https://pkg.go.dev/badge/github.com/DiVotek/tbtop/packages/go/admin.svg" alt="Go Reference"></a>
  <a href="https://www.npmjs.com/package/@tbtop/admin"><img src="https://img.shields.io/npm/v/@tbtop/admin.svg?label=%40tbtop%2Fadmin" alt="npm @tbtop/admin"></a>
  <a href="https://www.npmjs.com/package/@tbtop/inertia-admin"><img src="https://img.shields.io/npm/v/@tbtop/inertia-admin.svg?label=%40tbtop%2Finertia-admin" alt="npm @tbtop/inertia-admin"></a>
  <a href="https://github.com/DiVotek/tbtop/actions/workflows/ci.yml"><img src="https://github.com/DiVotek/tbtop/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT"></a>
</p>

<p align="center">
  <a href="https://tbtop.dev">Website</a> ·
  <a href="https://docs.tbtop.dev">Docs</a> ·
  <a href="https://demo.tbtop.dev">Live demo</a> ·
  <a href="https://tbtop.dev/changelog">Changelog</a> ·
  <a href="https://tbtop.dev/compare/filament">vs Filament</a> ·
  <a href="https://tbtop.dev/compare/nova">vs Nova</a>
</p>

<p align="center"><img src="docs/assets/admin-posts.png" alt="The Tabletop admin: the posts table of the demo app" width="860"></p>

Tabletop is an open-source Laravel admin panel builder. You describe pages, tables, forms
and actions on the server, in your language. Every port emits the same JSON, and one React
client renders it over Inertia. No Livewire, no hosted service, no per-seat fee.

- **Page-first.** A screen is your code: any forms, tables and links between them, with the
  queries and the save in your hands. For plain CRUD, a generator writes the pages for you.
- **Same vocabulary everywhere.** The builders, option names and Laravel rule strings are the
  same in PHP, Go, Rust and TypeScript, cased the way each language cases them.
- **One contract.** A JSON Schema in [`packages/contracts`](packages/contracts) is the wire
  grammar, and every port is tested against one kitchen-sink fixture, so the sides can't drift.
- **Your framework stays the owner** of models, policies, queues and validation. Tabletop owns
  the admin screens, not your architecture.

We build every client project on it, and our own CMS ([tbtop/cms](https://github.com/DiVotek/tbtop-cms)).

## The same table in four languages

PHP (Laravel)

```php
$s->table('posts')
    ->columns([
        Column::make('title')->label('Title')->sortable()->searchable(),
        Column::make('views')->label('Views')->number()->sortable(),
    ])
    ->defaultSort('title', 'asc')
    ->query(fn () => Post::query());
```

Go (Laravel for Go)

```go
s.TableFor[models.Post]().
	Columns(
		admin.Col("title").Label("Title").Sortable().Searchable(),
		admin.Col("views").Label("Views").Number().Sortable(),
	).
	DefaultSort("title", "asc")
```

TypeScript (Node.js, Bun, Workers)

```ts
s.table("posts")
	.columns([
		Column.make("title").label("Title").sortable().searchable(),
		Column.make("views").label("Views").number().sortable(),
	])
	.defaultSort("title", "asc")
	.query(() => db.selectFrom("posts").selectAll());
```

Rust (Laravel for Rust)

```rust
s.table_for::<Post>()
    .columns(vec![
        Column::new("title").label("Title").sortable().searchable(),
        Column::new("views").label("Views").number().sortable(),
    ])
    .default_sort("title", SortDir::Asc)
```

All four produce the same JSON and the same screen. Where rows come from stays idiomatic:
an Eloquent query, a typed Go model, a Kysely query, a Rust model.

## Status

Everything ships in lockstep from one tag (now `1.0.0-rc.1`, the release candidate for 1.0).
The DSL and the client contract are frozen: only fixes go in until 1.0.0. Coming from 0.x, read
[UPGRADE.md](UPGRADE.md).

| Port | Package | Status | Needs |
|---|---|---|---|
| PHP | [`tbtop/admin`](packages/php) on Packagist | 1.0 release candidate | PHP 8.4+, Laravel 12 or 13 |
| Go | [`github.com/DiVotek/tbtop/packages/go`](packages/go) | 1.0 release candidate | Go 1.27+, [Laravel for Go](https://laravel.com/go/docs) v0.7.0+ |
| Node.js | [`@tbtop/admin`](packages/node) on npm | 1.0 release candidate | Node 22+, Bun or Cloudflare Workers |
| Rust | [`tbtop-admin`](packages/rust) on crates.io | 1.0 release candidate | Rust 1.99+, laravel-rust 0.7 |
| Client | [`@tbtop/inertia-admin`](packages/client) on npm | Shared by all ports | React 19, Inertia 3 |

## Quick start

PHP:

```bash
composer require tbtop/admin
npm install @tbtop/inertia-admin
php artisan vendor:publish --tag="tbtop-admin-config"
php artisan migrate
php artisan admin:install          # --auth adds sign-in and password reset pages
php artisan make:tbtop-page Posts  # or make:tbtop-resource Post for list, create and edit
```

`admin:install` prints four more steps (Vite input, root view, Tailwind v4, build). The full
walkthrough is in [packages/php](packages/php#installation).

Go:

```bash
go get github.com/DiVotek/tbtop/packages/go@latest
```

```go
// bootstrap/app.go
Packages: []laravel.Package{
	admin.New(panel.Admin()),
},
```

The panel serves its own prebuilt React client, so a Go host needs no Vite for the admin.
See [packages/go](packages/go#usage).

Node.js:

```bash
npm install @tbtop/admin @tbtop/inertia-admin @inertiajs/react react react-dom
```

`createAdmin().handle(request)` is a Web `fetch` handler for Bun, Hono, Workers or any
Web-standard server. See [packages/node](packages/node) and its [host guide](packages/node/docs/README.md).

Rust: `cargo install tbtop-admin --version 1.0.0-rc.1 --features cli` (cargo skips a release
candidate unless you name its version), then `tbtop-admin install` in a `laravel new --rust` app.
See [packages/rust](packages/rust) and `apps/rust-demo`.

## What you get

- **Tables:** sorting, global and per-column search, filters, filter tabs, grouping, summaries,
  drag-to-reorder, inline-editable cells, row, bulk and header actions, CSV/XLSX export.
- **Forms:** 26 field kinds, from text and selects (static, searchable, async, creatable) to
  repeaters, relations, uploads, media and richtext with embedded blocks. Translatable fields
  get per-locale tabs.
- **Validation written once:** Laravel rules on the field. The declarative subset ships to the
  client for on-blur checks; the server stays the only boundary.
- **Actions with a closed set of effects:** `notify`, `redirect`, `refreshTable`, `resetForm`,
  `closeModal`, `haltModal`, `copyToClipboard`, `setFormData`. Server closures resolve by name
  and never travel over the wire.
- **The shell is DSL too:** sidebar, top bar or icon rail, navigation groups, the ⌘K command
  palette, database notifications, several panels with their own guard, prefix and locales.
- **Media library** with folders and image variants (PHP and Go).
- **Auth scaffolding:** sign-in, password reset, profile, optional TOTP two-factor
  (`admin:install --auth --2fa`).
- **Your React where you need it:** a custom field, block, live widget or whole page is one
  React component you use from the server by name. No fork.
- **Testing helpers** that drive a page through its real endpoints: `tbtop(Page::class)` in
  PHP, `admintest` in Go, `testAdmin()` in Node.

## For AI agents

Tabletop is built to be written by an agent as much as by a person.

- **MCP endpoint.** A panel can expose `search`, `query` and `execute` to an agent, running as
  the signed-in user with that user's gates and validation. `execute` is flagged destructive,
  so the MCP client can ask first. Available in PHP, Go and Node.
  Guide: [docs.tbtop.dev/docs/integrations/mcp](https://docs.tbtop.dev/docs/integrations/mcp).
- **Authoring guide for agents:** [`docs/ai`](docs/ai/README.md), short, lookup-shaped and
  verified against source, with a method reference generated from the PHP docblocks
  ([`docs/ai/api`](docs/ai/api)).
- **Go:** every exported name is documented (a test keeps it that way), so
  `go doc github.com/DiVotek/tbtop/packages/go/admin` is the reference for the installed
  version. The module ships the [`tbtop-admin-go`](packages/go/skills) skill;
  `laravel skills:install` writes it into `.agents/skills/`.
- **Reference corpus:** the demo apps ([`apps/demo`](apps/demo/app/Admin/Pages),
  [`apps/go-demo`](apps/go-demo/panel), [`apps/node-demo`](apps/node-demo)) use every feature
  and are the place to copy patterns from.
- **Site summary for agents:** [tbtop.dev/llms.txt](https://tbtop.dev/llms.txt).

## Repository layout

| Path | What |
|---|---|
| `packages/php` | `tbtop/admin`: PHP DSL, controllers, effects, navigation, uploads, media, MCP |
| `packages/go` | the Go module: DSL, panels, MCP server, `admintest`, `enum` |
| `packages/node` | `@tbtop/admin`: the TypeScript DSL and a Web `fetch` server |
| `packages/rust` | `tbtop-admin`: the Rust DSL and Laravel for Rust runtime, with an embedded client |
| `packages/client` | `@tbtop/inertia-admin`: the React renderer every port shares |
| `packages/contracts` | `structure.schema.json` and the kitchen-sink fixture |
| `apps/demo`, `apps/go-demo`, `apps/node-demo`, `apps/rust-demo` | reference apps, one per stack |
| `docs/ai` | the authoring guide and generated API reference |

## Run the demo locally

```bash
(cd packages/client && bun install)
cd apps/demo
composer install && npm install
cp .env.example .env && php artisan key:generate
touch database/database.sqlite
php artisan migrate --seed && php artisan storage:link
npm run dev                     # keep it running
php artisan serve --port=8090   # second terminal
# http://127.0.0.1:8090/admin/posts, admin@admin.com / password
```

Or click through the hosted sandbox at [demo.tbtop.dev](https://demo.tbtop.dev) (PHP,
resets every hour). Go and Node demos: [`apps/go-demo`](apps/go-demo/README.md),
[`packages/node`](packages/node#host).

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) and the root [CLAUDE.md](CLAUDE.md) (architecture and
"where does code go"). A new field or block kind changes the contract: schema, builder and
client component go in one PR. Security reports: [SECURITY.md](SECURITY.md).

## License

MIT. Built by [DiVotek](https://divotek.com).
