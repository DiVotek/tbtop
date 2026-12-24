# Tabletop for Go

[![Go Reference](https://pkg.go.dev/badge/github.com/DiVotek/tbtop/packages/go/admin.svg)](https://pkg.go.dev/github.com/DiVotek/tbtop/packages/go/admin)

> Part of [Tabletop](https://github.com/DiVotek/tbtop): the same admin DSL and React client in
> [PHP](https://github.com/DiVotek/tbtop/tree/main/packages/php), Go,
> [Rust](https://github.com/DiVotek/tbtop/tree/rust/packages/rust) and
> [Node.js](https://github.com/DiVotek/tbtop/tree/main/packages/node).

An admin panel builder for [Laravel for Go](https://laravel.com/go/docs): the Go port of
`tbtop/admin`. Pages, tables, forms and actions are written in Go and rendered by the
`@tbtop/inertia-admin` React client over Inertia.

**Website: [tbtop.dev/go](https://tbtop.dev/go)**

API reference: [pkg.go.dev/github.com/DiVotek/tbtop/packages/go/admin](https://pkg.go.dev/github.com/DiVotek/tbtop/packages/go/admin).

> **0.x.** The Go module ships in lockstep with `tbtop/admin`: one version, one release. Until
> 1.0 a minor release may change the API; [UPGRADE.md](../../UPGRADE.md) lists the steps.

## Install

Go 1.27+ and a [Laravel for Go](https://laravel.com/go/docs) app:

```bash
go get github.com/DiVotek/tbtop/packages/go@latest
```

Then set the panel up, from the app's root:

```bash
go run github.com/DiVotek/tbtop/packages/go/cmd/tbtop install
go mod tidy
go run . migrate
go run . admin:user --email you@example.com
```

`install` writes `panel/panel.go` (the panel at `/admin`, with sign-in, password reset,
profile and email verification from `adminauth`) and `panel/dashboard.go`, an `admin:user`
command that creates a user who can sign in, and lists the panel in `bootstrap/app.go`'s
`Packages`. `--2fa` adds two-factor sign-in, `--media` the media library, each with its
migration listed in `database/migrations`; `--no-auth` leaves sign-in to the app and
`--prefix` moves the panel. It only adds: an existing file stays as it is unless `--force`,
and running it twice changes nothing. No Vite: the panel serves the prebuilt client.

Then write a model's pages from its table:

```bash
go run . make:tbtop-resource Post            # --group Content, --no-nav, --table, --force
```

It writes `panel/posts.go` (list with search, sort and bulk delete, a create and an edit page
with fields and rules read from the columns, `unique` and `exists` from the indexes and
foreign keys, a relation picker where the foreign table has a model) and lists the pages in
the panel. Without a `models.Post` it writes one from the table, with its `belongs_to`
fields; before the migration ran it reads the columns from `models.Post` instead. A table
with `deleted_at` gets Trashed and All tabs. The output is plain app code to edit.

The module is `github.com/DiVotek/tbtop/packages/go`; its tags are `packages/go/vX.Y.Z`, the
same version as `tbtop/admin` and `@tbtop/inertia-admin`. Import the packages you use:

| Import | What |
|---|---|
| `github.com/DiVotek/tbtop/packages/go/admin` | DSL, panels, pages, the panel package (`admin.New`) |
| `github.com/DiVotek/tbtop/packages/go/admin/mcp` | MCP server for AI agents (`mcp.New`) |
| `github.com/DiVotek/tbtop/packages/go/admin/admintest` | test helpers that drive a panel like the client does |
| `github.com/DiVotek/tbtop/packages/go/enum` | enum cases, labels and colors without importing the admin |

The [demo app](../../apps/go-demo) uses every feature.

## Usage

Install the panel as a package in `bootstrap/app.go`:

```go
Packages: []laravel.Package{
	admin.New(panel.Admin()),
},
```

A panel lists its pages, and a page builds its nodes:

```go
package panel

import (
	"github.com/DiVotek/tbtop/packages/go/admin"

	"app/models"
)

func Admin() *admin.Panel {
	return &admin.Panel{
		ID:     "admin",
		Prefix: "/admin",
		Brand:  "My Admin",
		Driver: admin.SQLDriver{},
		Pages:  []*admin.Page{postsPage()},
	}
}

func postsPage() *admin.Page {
	return &admin.Page{
		Path:  "posts",
		Title: "Posts",
		Nav:   &admin.NavEntry{Label: "Posts", Icon: "file-text"},
		View: func(s *admin.S, page *admin.PageCtx) (admin.Node, error) {
			return s.TableFor[models.Post]().
				Columns(
					admin.Col("title").Label("Title").Sortable().Searchable(),
					admin.Col("views").Label("Views").Number().Sortable(),
				).
				DefaultSort("title", "asc"), nil
		},
	}
}
```

The host app owns auth: a real panel also sets `User`, `LoginPath` and `Logout`. Or let the
`adminauth` package set them and serve the pages PHP's `admin:install --auth` scaffolds:
sign-in, password reset, email verification (when the user type implements
`auth.MustVerifyEmail`), a profile page and, with `TwoFactor`, TOTP two-factor with recovery
codes:

```go
admin.Panel{
	// ...
	Packages: []admin.Package{&adminauth.Auth[models.User]{TwoFactor: true}},
}
```

Two-factor needs four columns on `users`: add `adminauth.TwoFactorMigration` to the app's
migrations. `ProfileOnly` keeps the host's own sign-in and adds only the profile page. See
[`apps/go-demo/panel`](../../apps/go-demo/panel) for that, and for forms, actions, media and
the MCP server.

### Languages

`Locales` are the panel's UI languages; the package ships `en` and `uk`. Every panel request
runs in the language the user picked (`lang.WithLocale`), so `lang.Get` in your pages, the
framework's messages and the reset and verification mails follow it. Write labels, titles and
option labels in English and translate them in the app's `lang/uk.json`, like any other text of
the app; validation messages read the same files. The package ships Ukrainian for Laravel's own
messages (validation templates, login and reset texts, the mails), so a Ukrainian panel shows its
errors in Ukrainian out of the box; they apply app-wide, and a line you fill in the app's
`lang/uk.json` wins over the package's (`laravel lang:publish uk` writes every template with an
empty value, which counts as missing, so the package's text stays). Text without a translation is
shown as written.

The panel's own words ("Save", "Delete", the table's texts) are catalog keys such as
`action.save`, which the package registers with the framework under the `tbtop-admin::` prefix, like a
Laravel package's translations. Override any of them in the app's lang file for that language
(`"tbtop-admin::action.save": "Store"` in `lang/en.json`), on the server and in the client alike, or add
a language with a new file holding the keys; a key the file leaves out keeps the package's text,
English for a language the package doesn't ship.

The module needs laravel-go v0.5.0 or newer, for its `lang` package. The host's user type implements
`auth.Authenticatable` (`AuthIdentifier`, `AuthPassword`, `AuthRememberToken`, value
receivers); [`apps/go-demo/models/user.go`](../../apps/go-demo/models/user.go) shows them.
Keep `AuthIdentifier` the decimal id (`strconv.FormatInt(u.ID, 10)`), or signed-in admins
lose their sessions on the upgrade.

## The client

The panel serves its own prebuilt React client: the build of
[`packages/client/standalone`](../client/standalone), embedded in this module with `go:embed`
(about 3.5 MB, 0.8 MB gzipped) and served under `/vendor/tbtop-admin/`. Its pages render
through the package's own root view, so a host needs no Vite, no `app.html` and no `app.tsx`
for the panel; the host's `inertia.Middleware` is skipped on the panel's routes (its shared
props and options do not reach the panel, which shares its own), and its
public site keeps its own build.

Which client a panel loads, first match wins:

1. `Panel.Client` the host set: its own bundle, or `admin.HostClient()` for the host's Vite
   build and root view (how [`apps/go-demo`](../../apps/go-demo) develops the client).
2. The client a panel `Package` sets in `ExtendPanel` while `Panel.Client` is nil.
3. `admin.DefaultClient()`.

The panel's Inertia version comes from each client's manifest, so change a client by
shipping a new bundle (or a client of your own), not by overriding its files under
`public/vendor/<namespace>/`: an open tab would keep the old JS until a full reload.

### Plugins: your own fields on top

Field clients and blocks of a package or the host load on top of the client as
`Panel.ClientPlugins`, with no rebuild of the admin. The default client shares `react`,
`react-dom`, `react-dom/client`, `react/jsx-runtime`, `@inertiajs/react` and
`@tbtop/inertia-admin` through an import map, so a plugin imports them as usual and its
registrations land in the admin's registry. The panel loads every plugin before the client
starts.

```tsx
// rating.tsx, the plugin's entry
import "./rating.css"; // @import "@tbtop/inertia-admin/plugin.css"; @source ".";
import { defineFieldClient } from "@tbtop/inertia-admin";
defineFieldClient("rating", Rating);
```

Build it with Vite and `adminPlugin()` from `@tbtop/inertia-admin/vite`: it makes those six
modules external, sets `base: "./"` and the manifest the panel reads, and drops from the
plugin's CSS every rule the admin's stylesheet already has. Then embed the output and add it:

```ts
// vite.config.ts
import { adminPlugin } from "@tbtop/inertia-admin/vite";

export default defineConfig({
	plugins: [react(), tailwindcss(), adminPlugin()],
	build: { outDir: "rating/bundle", rollupOptions: { input: "rating.tsx" } },
});
```

```go
//go:embed all:rating/bundle
var rating embed.FS

files, _ := fs.Sub(rating, "rating/bundle")
panel.ClientPlugins = append(panel.ClientPlugins,
	&admin.Client{Namespace: "blog-rating", Files: files, Entry: "rating.tsx"})
```

`plugin.css` gives the plugin the admin's tokens, variants and utilities and emits only the
utilities its own files use (no preflight). A package appends its plugin in `ExtendPanel`, as
the cms does. Plugins need a client that shares its modules (the default one); a
`HostClient()` panel imports them in the host's own entry instead: there the plugins packages
add are left out (logged), and a plugin the host sets itself stops the start.

Two Tailwind builds cannot share one cascade order: a utility only the plugin has, loaded
after the admin's stylesheet, wins over an admin variant on the same property
(`inline-grid md:hidden` in a plugin, with `md:hidden` from the admin). Keep a plugin's
classes on its own elements.

After a change in `packages/client/src`, rebuild the embedded bundle in the same commit:
`bun run build:standalone` in `packages/client` (CI and the release fail on a stale one).

## Testing

```bash
cd packages/go
go test ./...
```

## Docs

The reference is the doc comments: `go doc github.com/DiVotek/tbtop/packages/go/admin` starts
with an overview, and every exported name is documented (a test keeps it that way). Runnable
examples live in `admin/example_test.go`. For agents, [`skills/tbtop-admin-go`](skills) is a
capability map: what the DSL can do and where each feature lives in the installed module.
`laravel skills:install` writes it, and the skills of the app's panel packages, into
`.agents/skills/` and lists them in a marked block of `AGENTS.md` (see [skills/README.md](skills/README.md)).
