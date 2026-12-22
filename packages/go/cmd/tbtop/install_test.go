package main

import (
	"bytes"
	"go/parser"
	"go/token"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// skeleton writes the files of a fresh Laravel for Go app that install reads.
func skeleton(t *testing.T) string {
	t.Helper()
	dir := t.TempDir()
	bootstrap, err := os.ReadFile("../../internal/scaffold/testdata/bootstrap.go.txt")
	if err != nil {
		t.Fatal(err)
	}
	files := map[string]string{
		"go.mod":           "module app\n\ngo 1.27\n",
		"bootstrap/app.go": string(bootstrap),
		"models/user.go": "package models\n\nimport \"context\"\n\nimport \"time\"\n\ntype User struct {\n\tID int64\n\tName, Email, Password string\n\tEmailVerifiedAt *time.Time\n}\n\n" +
			"func CurrentUser(ctx context.Context) *User { return nil }\n",
		"commands/commands.go": "package commands\n\nimport laravel \"go.laravel.com\"\n\nvar All = []laravel.Command{\n\t&Inspire{},\n}\n",
		"database/migrations/migrations.go": "package migrations\n\nimport \"go.laravel.com/db\"\n\nvar All = []db.Migration{\n" +
			"\t{Name: \"0001_01_01_000000_create_users_table\", Run: createUsersTable},\n}\n",
	}
	for name, src := range files {
		path := filepath.Join(dir, name)
		if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(path, []byte(src), 0o644); err != nil {
			t.Fatal(err)
		}
	}

	return dir
}

func read(t *testing.T, dir, name string) string {
	t.Helper()
	src, err := os.ReadFile(filepath.Join(dir, name))
	if err != nil {
		t.Fatal(err)
	}
	if _, err := parser.ParseFile(token.NewFileSet(), name, src, 0); err != nil && strings.HasSuffix(name, ".go") {
		t.Fatalf("%s does not parse: %v", name, err)
	}

	return string(src)
}

func runInstall(t *testing.T, dir string, args ...string) string {
	t.Helper()
	opts, err := parseInstall(args)
	if err != nil {
		t.Fatal(err)
	}
	rep, err := install(dir, opts)
	if err != nil {
		t.Fatal(err)
	}
	var out bytes.Buffer
	rep.print(&out)

	return out.String()
}

func TestInstallWiresPanelAuthAndMigrations(t *testing.T) {
	dir := skeleton(t)
	out := runInstall(t, dir, "--2fa", "--media")

	panel := read(t, dir, "panel/panel.go")
	for _, want := range []string{
		`Prefix: "/admin"`,
		`Packages:  []admin.Package{&adminauth.Auth[models.User]{TwoFactor: true}}`,
		`Media: &admin.Media{}`,
		"dashboardPage(),\n\t\t\tadmin.MediaLibraryPage(),",
		`"app/models"`,
	} {
		if !strings.Contains(panel, want) {
			t.Errorf("panel.go lacks %s:\n%s", want, panel)
		}
	}
	read(t, dir, "panel/dashboard.go")
	if user := read(t, dir, "commands/admin_user.go"); !strings.Contains(user, `"admin:user"`) || !strings.Contains(user, "hash.Make") {
		t.Errorf("admin_user.go:\n%s", user)
	}
	if !strings.Contains(read(t, dir, "bootstrap/app.go"), "Packages: []laravel.Package{admin.New(panel.Admin())}") {
		t.Error("bootstrap/app.go does not list the panel")
	}
	if !strings.Contains(read(t, dir, "commands/commands.go"), "&AdminUser{},") {
		t.Error("commands.All lacks AdminUser")
	}
	migrations := read(t, dir, "database/migrations/migrations.go")
	for _, want := range []string{"adminauth.TwoFactorMigration,", "admin.MediaMigration,", `"github.com/DiVotek/tbtop/packages/go/admin/adminauth"`} {
		if !strings.Contains(migrations, want) {
			t.Errorf("migrations.go lacks %s:\n%s", want, migrations)
		}
	}
	for _, want := range []string{"Written:   panel/panel.go", "Updated:   bootstrap/app.go", "go run . admin:user"} {
		if !strings.Contains(out, want) {
			t.Errorf("report lacks %q:\n%s", want, out)
		}
	}

	again := runInstall(t, dir, "--2fa", "--media")
	if strings.Contains(again, "Updated:") || strings.Contains(again, "Written:") {
		t.Errorf("a second run changed files:\n%s", again)
	}
	if strings.Count(read(t, dir, "database/migrations/migrations.go"), "admin.MediaMigration") != 1 {
		t.Error("a second run listed the migration twice")
	}
}

func TestInstallWithoutAuth(t *testing.T) {
	dir := skeleton(t)
	out := runInstall(t, dir, "--no-auth", "--prefix", "backoffice/")
	panel := read(t, dir, "panel/panel.go")
	for _, want := range []string{`Prefix: "/backoffice"`, `LoginPath: "/login"`, "Logout:    auth.Logout"} {
		if !strings.Contains(panel, want) {
			t.Errorf("panel.go lacks %s:\n%s", want, panel)
		}
	}
	if strings.Contains(panel, "adminauth") {
		t.Error("--no-auth panel uses adminauth")
	}
	if _, err := os.Stat(filepath.Join(dir, "commands/admin_user.go")); err == nil {
		t.Error("--no-auth wrote admin:user")
	}
	if !strings.Contains(out, "LoginPath") {
		t.Errorf("report:\n%s", out)
	}
}

func TestInstallRefusals(t *testing.T) {
	if _, err := parseInstall([]string{"--no-auth", "--2fa"}); err == nil {
		t.Error("--no-auth --2fa accepted")
	}
	if _, err := parseInstall([]string{"--prefix", "/"}); err == nil {
		t.Error("root prefix accepted")
	}
	for _, prefix := range []string{`/ad"min`, `/a\\b`, "/a b", "/a//b"} {
		if _, err := parseInstall([]string{"--prefix", prefix}); err == nil {
			t.Errorf("prefix %q accepted", prefix)
		}
	}
	if _, err := install(t.TempDir(), installOptions{Auth: true, Prefix: "/admin"}); err == nil {
		t.Error("install outside an app: no error")
	}
	dir := skeleton(t)
	_ = os.Remove(filepath.Join(dir, "models/user.go"))
	if out := runInstall(t, dir); !strings.Contains(out, "No models.User") {
		t.Errorf("no warning without a User model:\n%s", out)
	}
	// A User without the fields admin:user sets is no User for it either.
	dir = skeleton(t)
	thin := "package models\n\nimport \"context\"\n\ntype User struct{ ID int64 }\n\nfunc CurrentUser(ctx context.Context) *User { return nil }\n"
	if err := os.WriteFile(filepath.Join(dir, "models/user.go"), []byte(thin), 0o644); err != nil {
		t.Fatal(err)
	}
	if out := runInstall(t, dir); !strings.Contains(out, "EmailVerifiedAt") {
		t.Errorf("no warning for a User without Password and EmailVerifiedAt:\n%s", out)
	}
}
