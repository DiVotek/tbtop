package admin_test

import (
	"encoding/json"
	"path/filepath"
	"strings"
	"testing"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/admintest"
	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/db"
	"go.laravel.com/db/sqlite"
	"go.laravel.com/inertia"
	"go.laravel.com/laraveltest"
)

// Restore and force delete used to show on every row of a SoftDeletes table,
// live rows included, where the server refuses them. Each row now carries
// `_trashed` and the two row actions hide unless it is true.
func TestSoftDeletesRowActionsShowOnlyOnTrashedRows(t *testing.T) {
	notes := admin.SQLSoftDeletes{Table: "notes"}
	panel := &admin.Panel{Prefix: "/admin", AllowGuests: true, Pages: []*admin.Page{{
		Path: "notes", Title: "Notes",
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			table := s.Table("notes").Source(admin.TableSource{Table: "notes"}).
				Columns(admin.Col("title")).
				Query(func(*admin.Ctx) (any, error) { return db.Table("notes"), nil })

			return s.SoftDeletes(table, notes), nil
		},
	}}}
	client := laraveltest.New(t, laravel.Options{
		Drivers:    []db.Driver{sqlite.Driver},
		Packages:   []laravel.Package{admin.New(panel)},
		Middleware: func(m *laravel.Middleware, _ *config.Config) { m.Web.Append(inertia.Middleware{}) },
	}, laraveltest.Env(map[string]string{
		"SESSION_DRIVER": "memory", "INERTIA_SSR": "false",
		"DATABASE_URL": "sqlite://" + filepath.Join(t.TempDir(), "app.sqlite"),
	}))
	ctx := client.Context()
	for _, sql := range []string{
		"create table notes (id integer primary key, title text, deleted_at text)",
		"insert into notes (id, title, deleted_at) values (1, 'Gone', '2026-12-01'), (2, 'Live', null)",
	} {
		if _, err := db.Exec(ctx, sql); err != nil {
			t.Fatal(err)
		}
	}

	res := client.Get("/admin/notes/tables/notes?tab=withTrashed").AssertOK()
	var body struct {
		Data struct {
			Data []map[string]any `json:"data"`
		} `json:"data"`
	}
	if err := json.Unmarshal([]byte(res.Body), &body); err != nil {
		t.Fatal(err)
	}
	trashed := map[string]any{}
	for _, row := range body.Data.Data {
		trashed[row["title"].(string)] = row["_trashed"]
	}
	if trashed["Gone"] != true || trashed["Live"] != false {
		t.Fatalf("_trashed = %v, want Gone true and Live false", trashed)
	}

	wire, _ := json.Marshal(admintest.New(t, client.Client, "/admin").Page("notes").Response().JSON)
	page := string(wire)
	onlyTrashed := `"hiddenIf":{"cond":{"field":"_trashed","op":"truthy"},"op":"not"}`
	if n := strings.Count(page, onlyTrashed); n != 2 {
		t.Fatalf("row actions hidden on live rows: %d, want 2 in %s", n, page)
	}
}
