package admin

import (
	"embed"
	"encoding/json"
	"errors"
	"fmt"
	"hash/fnv"
	"html"
	"html/template"
	"io/fs"
	"strings"
	"sync"

	"go.laravel.com/inertia"
	"go.laravel.com/view"
	"go.laravel.com/vite"
	"go.laravel.com/web"
)

// Client is the browser client a panel's pages load: a Vite build of an entry
// that resolves the admin/page and admin/error Inertia components. The panel
// serves its files under /vendor/<Namespace>/ and renders its pages through
// its own root view, so the host needs no client build, no app.html and no
// Vite for the panel.
//
// Which client a panel loads, first match wins:
//
//   - Panel.Client the host set: its own bundle, or HostClient() for the
//     host's Vite build (apps/go-demo).
//   - The one a Package sets in ExtendPanel, when Panel.Client is still nil:
//     a package with its own field clients or blocks (the cms) ships the
//     admin client and its parts as one bundle.
//   - DefaultClient(), the admin's own prebuilt client.
//
// A host with field clients or blocks of its own builds its own entry (see
// packages/client/standalone) and either sets the result as a Client or
// keeps HostClient().
type Client struct {
	// Namespace is where Files are served, /vendor/<Namespace>/; it names the
	// package that ships them, such as "tbtop-admin" or "tbtop-cms". A
	// public/vendor/<Namespace>/<file> of the host overrides one file.
	Namespace string
	// Files is the Vite build output: .vite/manifest.json and the files it
	// names. Build with base "./" so chunks and fonts load from Namespace.
	Files fs.FS
	// Entry is the entry's key in the manifest, such as "app.tsx".
	Entry string

	host bool

	once sync.Once
	tags []clientTag
	hash string
	err  error
}

type clientTag struct {
	file string
	css  bool
}

//go:embed all:client/bundle
var defaultBundle embed.FS

//go:embed client/views
var clientViews embed.FS

// clientViewNamespace holds the root view panels with a bundle render through.
const clientViewNamespace = "tbtop-admin-client"

var defaultClient = sync.OnceValue(func() *Client {
	files, err := fs.Sub(defaultBundle, "client/bundle")
	if err != nil {
		panic(err)
	}

	return &Client{Namespace: "tbtop-admin", Files: files, Entry: "app.tsx"}
})

// DefaultClient is the admin's prebuilt client, embedded in this package and
// in step with its version: packages/client/standalone built by
// `bun run build:standalone` in packages/client.
func DefaultClient() *Client { return defaultClient() }

// HostClient keeps the panel on the host's own client build: its pages render
// through the root view and the inertia.Middleware of the host's web group,
// and the host's Vite entry resolves admin/page and admin/error (as
// apps/go-demo does). Use it when the host builds the admin client itself.
func HostClient() *Client { return &Client{host: true} }

// Version is the bundle's Inertia asset version, a hash of its manifest: a
// visit that sends another one reloads the page in full. Empty for a
// HostClient, whose version is the host's.
func (c *Client) Version() string {
	if c == nil || c.host || c.load() != nil {
		return ""
	}

	return c.hash
}

// IsHost reports a HostClient.
func (c *Client) IsHost() bool { return c != nil && c.host }

// client is the client the panel loads: Panel.Client, else DefaultClient.
func (p *Panel) client() *Client {
	if p.Client != nil {
		return p.Client
	}

	return DefaultClient()
}

// check fails at start on a bundle the panel could not load.
func (c *Client) check() error {
	if c.host {
		return nil
	}
	switch {
	case c.Namespace == "" || strings.HasPrefix(c.Namespace, ".") || strings.ContainsAny(c.Namespace, "/\\ "):
		return fmt.Errorf("admin: Client.Namespace %q must be one path segment, such as tbtop-admin", c.Namespace)
	case c.Files == nil:
		return fmt.Errorf("admin: Client %q has no Files", c.Namespace)
	case c.Entry == "":
		return fmt.Errorf("admin: Client %q has no Entry", c.Namespace)
	}

	return c.load()
}

// manifestEntry is one chunk of a Vite manifest.
type manifestEntry struct {
	File    string   `json:"file"`
	CSS     []string `json:"css"`
	Imports []string `json:"imports"`
	IsEntry bool     `json:"isEntry"`
}

// load reads the manifest once: the entry's stylesheets and script, and the
// version Inertia compares on each visit.
func (c *Client) load() error {
	c.once.Do(func() {
		if c.Files == nil {
			c.err = fmt.Errorf("admin: Client %q has no Files", c.Namespace)

			return
		}
		raw, err := fs.ReadFile(c.Files, ".vite/manifest.json")
		if err != nil {
			c.err = fmt.Errorf("admin: Client %q has no Vite manifest (.vite/manifest.json): build it with manifest: true: %w", c.Namespace, err)

			return
		}
		var manifest map[string]manifestEntry
		if err := json.Unmarshal(raw, &manifest); err != nil {
			c.err = fmt.Errorf("admin: Client %q: read its Vite manifest: %w", c.Namespace, err)

			return
		}
		entry, ok := manifest[c.Entry]
		if !ok || entry.File == "" {
			c.err = fmt.Errorf("admin: Client %q: its Vite manifest has no entry %q", c.Namespace, c.Entry)

			return
		}
		seen := map[string]bool{}
		c.collectCSS(manifest, c.Entry, seen)
		c.tags = append(c.tags, clientTag{file: entry.File})
		h := fnv.New64a()
		h.Write(raw)
		c.hash = fmt.Sprintf("%x", h.Sum64())
	})

	return c.err
}

// collectCSS adds the stylesheets of key and of the chunks it imports, once each.
func (c *Client) collectCSS(manifest map[string]manifestEntry, key string, seen map[string]bool) {
	if seen[key] {
		return
	}
	seen[key] = true
	chunk := manifest[key]
	for _, imported := range chunk.Imports {
		c.collectCSS(manifest, imported, seen)
	}
	for _, file := range chunk.CSS {
		if !seen["css:"+file] {
			seen["css:"+file] = true
			c.tags = append(c.tags, clientTag{file: file, css: true})
		}
	}
}

// html is the tags that load the bundle, for the root view's head.
func (c *Client) html(r *web.Request) template.HTML {
	nonce := ""
	if n := vite.CSPNonce(r.Context()); n != "" {
		nonce = ` nonce="` + html.EscapeString(n) + `"`
	}
	var b strings.Builder
	for _, tag := range c.tags {
		src := html.EscapeString(view.VendorAsset(r, c.Namespace, tag.file))
		if tag.css {
			b.WriteString(`<link rel="stylesheet" href="` + src + `"` + nonce + ">\n")
		} else {
			b.WriteString(`<script type="module" src="` + src + `"` + nonce + "></script>\n")
		}
	}

	return template.HTML(b.String())
}

// clientRoot serves a panel's routes with its bundle: Inertia with the
// package's root view, the bundle's version and no SSR, in place of the
// host's inertia.Middleware, which the panel's routes skip. Its own type,
// so routing.Without(inertia.Middleware{}) leaves it in place.
type clientRoot struct {
	panel  *Panel
	client *Client
}

func (m clientRoot) Handle(r *web.Request, next web.Next) *web.Response {
	ui := inertia.Middleware{
		RootView: clientViewNamespace + "::app",
		Version:  func(*web.Request) string { return m.client.hash },
	}

	return ui.Handle(r, func(r *web.Request) *web.Response {
		inertia.WithoutSSR(r)
		inertia.ViewData(r, "assets", m.client.html(r))
		inertia.ViewData(r, "lang", m.panel.currentLocale(r, m.panel.user(r)))
		inertia.ViewData(r, "nonce", vite.CSPNonce(r.Context()))

		return next(r)
	})
}

// registerClients serves every panel bundle's files and the root view they
// render through; HostClient panels need neither.
func registerClients(panels []*Panel, assets func(string, fs.FS), views func(string, fs.FS)) error {
	byNamespace := map[string]*Client{}
	for _, p := range panels {
		c := p.client()
		if err := c.check(); err != nil {
			return fmt.Errorf("panel %q: %w", p.id(), err)
		}
		if c.host {
			continue
		}
		if other, taken := byNamespace[c.Namespace]; taken {
			if other != c {
				return errors.New("admin: two clients share the namespace " + c.Namespace + "; give each its own Client.Namespace")
			}

			continue
		}
		byNamespace[c.Namespace] = c
		assets(c.Namespace, c.Files)
	}
	if len(byNamespace) > 0 {
		root, err := fs.Sub(clientViews, "client/views")
		if err != nil {
			return err
		}
		views(clientViewNamespace, root)
	}

	return nil
}
