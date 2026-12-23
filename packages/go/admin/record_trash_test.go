package admin_test

import (
	"path/filepath"
	"testing"

	"github.com/DiVotek/tbtop/packages/go/admin"
	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/db"
	"go.laravel.com/db/sqlite"
	"go.laravel.com/inertia"
	"go.laravel.com/laraveltest"
)

// A record page binds its record's key: the actions act on that record alone,
// whatever id the request carries, and only while it is in the trash.
func recordTrashClient(t *testing.T) *laraveltest.Client {
	t.Helper()
	notes := admin.SQLSoftDeletes{Table: "notes"}
	panel := &admin.Panel{Prefix: "/admin", AllowGuests: true, Pages: []*admin.Page{{
		Path: "notes/{note}", Name: "note",
		View: func(s *admin.S, page *admin.PageCtx) (admin.Node, error) {
			key := page.Params["note"]

			return s.Stack(s.ActionsRow(s.RestoreRecordAction(notes, key), s.ForceDeleteRecordAction(notes, key))), nil
		},
	}}}
	options := laravel.Options{
		Drivers:  []db.Driver{sqlite.Driver},
		Packages: []laravel.Package{admin.New(panel)},
		Middleware: func(m *laravel.Middleware, _ *config.Config) {
			m.Web.Append(inertia.Middleware{})
		},
	}
	client := laraveltest.New(t, options, laraveltest.Env(map[string]string{
		"SESSION_DRIVER": "memory", "INERTIA_SSR": "false",
		"DATABASE_URL": "sqlite://" + filepath.Join(t.TempDir(), "app.sqlite"),
	}))
	ctx := client.Context()
	if _, err := db.Exec(ctx, "create table notes (id integer primary key, deleted_at text)"); err != nil {
		t.Fatal(err)
	}
	if _, err := db.Exec(ctx, "insert into notes (id, deleted_at) values (1, '2026-12-01'), (2, null), (3, '2026-12-01')"); err != nil {
		t.Fatal(err)
	}

	return client
}

func noteState(t *testing.T, client *laraveltest.Client, id int) string {
	t.Helper()
	rows, err := db.Table("notes").WhereEq("id", id).Count(client.Context())
	if err != nil {
		t.Fatal(err)
	}
	if rows == 0 {
		return "gone"
	}
	trashed, err := db.Table("notes").WhereEq("id", id).WhereNotNull("deleted_at").Count(client.Context())
	if err != nil {
		t.Fatal(err)
	}
	if trashed > 0 {
		return "trashed"
	}

	return "live"
}

func TestARecordActionActsOnItsPagesRecordOnly(t *testing.T) {
	client := recordTrashClient(t)
	client.PostJSON("/admin/notes/1/actions/restore", map[string]any{"payload": map[string]any{"row": map[string]any{"id": 3}}}).AssertOK()
	if noteState(t, client, 1) != "live" || noteState(t, client, 3) != "trashed" {
		t.Fatal("restore did not act on the page's record alone")
	}
	client.PostJSON("/admin/notes/3/actions/forceDelete", map[string]any{"payload": map[string]any{}}).AssertOK()
	if noteState(t, client, 3) != "gone" {
		t.Fatal("force delete left the page's trashed record")
	}
}

func TestARecordActionOnALiveRecordIsNotFound(t *testing.T) {
	client := recordTrashClient(t)
	client.PostJSON("/admin/notes/2/actions/forceDelete", map[string]any{"payload": map[string]any{}}).AssertNotFound()
	client.PostJSON("/admin/notes/2/actions/restore", map[string]any{"payload": map[string]any{}}).AssertNotFound()
	if noteState(t, client, 2) != "live" {
		t.Fatal("a record action touched a live record")
	}
}
