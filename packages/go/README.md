# Tabletop for Go

An admin panel builder for [Laravel for Go](https://laravel.com/go/docs): the Go port of
`tbtop/admin`. Pages, tables, forms and actions are written in Go and rendered by the
`@tbtop/inertia-admin` React client over Inertia.

**Website: [tbtop.dev/go](https://tbtop.dev/go)**

> **Early alpha.** The port runs, but there is no tagged release yet and its API can change at
> any time. To try it, clone the `go` branch and run the [demo app](../../apps/go-demo).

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

The host app owns auth: a real panel also sets `User`, `LoginPath` and `Logout`. See
[`apps/go-demo/panel`](../../apps/go-demo/panel) for that, and for forms, actions, media and
the MCP server.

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
2. The client a panel `Package` sets in `ExtendPanel` while `Panel.Client` is nil: a package
   with its own field clients or blocks ships the admin client and its parts as one bundle.
3. `admin.DefaultClient()`.

A host with field clients or blocks of its own builds an entry like
`packages/client/standalone/app.tsx` that imports its registrations first, with
`manifest: true` and `base: "./"`, embeds the output and sets it:

```go
//go:embed all:admin-client
var adminClient embed.FS

files, _ := fs.Sub(adminClient, "admin-client")
panel.Client = &admin.Client{Namespace: "my-admin", Files: files, Entry: "app.tsx"}
```

After a change in `packages/client/src`, rebuild the embedded bundle in the same commit:
`bun run build:standalone` in `packages/client` (CI and the release fail on a stale one).

## Testing

```bash
cd packages/go
go test ./...
```
