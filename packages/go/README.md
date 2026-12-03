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

## Testing

```bash
cd packages/go
go test ./...
```
