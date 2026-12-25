package admin_test

import (
	"io/fs"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
	"testing/fstest"

	laravel "go.laravel.com"
	"go.laravel.com/laraveltest"

	"github.com/DiVotek/tbtop/packages/go/admin"
)

type skilledPackage struct{ skills fs.FS }

func (skilledPackage) ExtendPanel(*admin.Panel) error { return nil }
func (p skilledPackage) Skills() fs.FS                { return p.skills }

// skillsClient runs in a temporary working directory, so the AGENTS.md the
// command writes there by default stays out of the module.
func skillsClient(t *testing.T, skills fstest.MapFS) *laraveltest.Client {
	t.Helper()
	t.Chdir(t.TempDir())
	panel := &admin.Panel{Prefix: "/admin", Packages: []admin.Package{skilledPackage{skills}}}

	return laraveltest.New(t, laravel.Options{Packages: []laravel.Package{admin.New(panel)}})
}

func readFile(t *testing.T, name string) string {
	t.Helper()
	body, err := os.ReadFile(name)
	if err != nil {
		t.Fatal(err)
	}

	return string(body)
}

// skills:install writes the admin's skills and every panel package's into
// .agents/skills, keeps them current on a rerun, leaves the app's own skills
// alone and removes the ones no package ships any more.
func TestSkillsInstallWritesAndUpdatesPackageSkills(t *testing.T) {
	dir := t.TempDir()
	shop := fstest.MapFS{
		"shop-go/SKILL.md":               {Data: []byte("v1")},
		"shop-go/scripts/source-path.sh": {Data: []byte("#!/bin/sh\n")},
	}
	client := skillsClient(t, shop)

	client.CommandArgs([]string{"skills:install", "--check", "--dir", dir}).AssertFailed().AssertErrorOutputContains("shop-go")
	client.CommandArgs([]string{"skills:install", "--dir", dir}).AssertSuccessful()
	if got := readFile(t, filepath.Join(dir, "shop-go", "SKILL.md")); got != "v1" {
		t.Fatalf("shop-go/SKILL.md = %q", got)
	}
	if _, err := os.Stat(filepath.Join(dir, "tbtop-admin-go", "SKILL.md")); err != nil {
		t.Fatalf("the admin's own skill is missing: %v", err)
	}
	client.CommandArgs([]string{"skills:install", "--check", "--dir", dir}).AssertSuccessful()

	// Scripts are executable, and one that lost the bit is out of date
	// (Windows has no executable bit).
	if runtime.GOOS != "windows" {
		script := filepath.Join(dir, "shop-go", "scripts", "source-path.sh")
		if info, err := os.Stat(script); err != nil || info.Mode()&0o100 == 0 {
			t.Fatalf("the script is not executable: %v %v", info, err)
		}
		if err := os.Chmod(script, 0o644); err != nil {
			t.Fatal(err)
		}
		client.CommandArgs([]string{"skills:install", "--check", "--dir", dir}).AssertFailed()
		client.CommandArgs([]string{"skills:install", "--dir", dir}).AssertSuccessful()
	}

	// A local edit counts as out of date and the next run replaces it.
	if err := os.WriteFile(filepath.Join(dir, "shop-go", "SKILL.md"), []byte("edited"), 0o644); err != nil {
		t.Fatal(err)
	}
	client.CommandArgs([]string{"skills:install", "--check", "--dir", dir}).AssertFailed()
	client.CommandArgs([]string{"skills:install", "--dir", dir}).AssertSuccessful()
	if got := readFile(t, filepath.Join(dir, "shop-go", "SKILL.md")); got != "v1" {
		t.Fatalf("shop-go/SKILL.md after the update = %q", got)
	}

	// The app's own skill of the same name is never touched.
	own := t.TempDir()
	if err := os.MkdirAll(filepath.Join(own, "shop-go"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(own, "shop-go", "SKILL.md"), []byte("mine"), 0o644); err != nil {
		t.Fatal(err)
	}
	client.CommandArgs([]string{"skills:install", "--dir", own}).AssertSuccessful().AssertErrorOutputContains("own skill")
	if got := readFile(t, filepath.Join(own, "shop-go", "SKILL.md")); got != "mine" {
		t.Fatalf("the app's own skill was changed to %q", got)
	}

	// A package that no longer ships a skill: the installed copy goes away.
	skillsClient(t, fstest.MapFS{}).CommandArgs([]string{"skills:install", "--dir", dir}).AssertSuccessful()
	if _, err := os.Stat(filepath.Join(dir, "shop-go")); !os.IsNotExist(err) {
		t.Fatalf("shop-go is still installed: %v", err)
	}
	if _, err := os.Stat(filepath.Join(dir, "tbtop-admin-go")); err != nil {
		t.Fatalf("tbtop-admin-go went away: %v", err)
	}
}

type otherSkilledPackage struct{ skilledPackage }

// One package on two panels ships its skills once; one skill name with
// different contents stops the command instead of one silently winning.
func TestSkillsInstallRefusesOneNameFromTwoPackages(t *testing.T) {
	t.Chdir(t.TempDir())
	shop := skilledPackage{fstest.MapFS{"shop-go/SKILL.md": {Data: []byte("v1")}}}
	twice := laraveltest.New(t, laravel.Options{Packages: []laravel.Package{admin.New(
		&admin.Panel{ID: "a", Prefix: "/a", Packages: []admin.Package{shop}},
		&admin.Panel{ID: "b", Prefix: "/b", Packages: []admin.Package{shop}},
	)}})
	twice.CommandArgs([]string{"skills:install", "--dir", t.TempDir()}).AssertSuccessful()

	// Two values of one package type with different contents clash too.
	other := skilledPackage{fstest.MapFS{"shop-go/SKILL.md": {Data: []byte("v2")}}}
	sameType := laraveltest.New(t, laravel.Options{Packages: []laravel.Package{admin.New(
		&admin.Panel{Prefix: "/admin", Packages: []admin.Package{shop, other}},
	)}})
	sameType.CommandArgs([]string{"skills:install", "--dir", t.TempDir()}).AssertFailed().AssertErrorOutputContains("rename one")

	clash := laraveltest.New(t, laravel.Options{Packages: []laravel.Package{admin.New(
		&admin.Panel{Prefix: "/admin", Packages: []admin.Package{shop, otherSkilledPackage{other}}},
	)}})
	clash.CommandArgs([]string{"skills:install", "--dir", t.TempDir()}).AssertFailed().AssertErrorOutputContains("rename one")
}

// skills:install lists every installed skill in AGENTS.md between markers,
// keeps the app's own text around the block, and --check fails on a stale list.
func TestSkillsInstallListsSkillsInAgentsFile(t *testing.T) {
	client := skillsClient(t, fstest.MapFS{
		"shop-go/SKILL.md": {Data: []byte("---\nname: shop-go\ndescription: Builds shop pages.\n---\n\n# Shop\n")},
	})
	if err := os.WriteFile("AGENTS.md", []byte("# My app\n\nOur own rules.\n"), 0o644); err != nil {
		t.Fatal(err)
	}

	client.CommandArgs([]string{"skills:install", "--check"}).AssertFailed().AssertErrorOutputContains("AGENTS.md")
	client.CommandArgs([]string{"skills:install"}).AssertSuccessful()
	got := readFile(t, "AGENTS.md")
	for _, want := range []string{
		"# My app\n\nOur own rules.\n\n<!-- BEGIN skills:install",
		"- [tbtop-admin-go](.agents/skills/tbtop-admin-go/SKILL.md): Where each part of the tbtop admin Go DSL",
		"- [shop-go](.agents/skills/shop-go/SKILL.md): Builds shop pages.\n<!-- END skills:install -->\n",
	} {
		if !strings.Contains(got, want) {
			t.Fatalf("AGENTS.md lacks %q:\n%s", want, got)
		}
	}
	client.CommandArgs([]string{"skills:install", "--check"}).AssertSuccessful()

	// The app's text after the block survives a rerun that changes the list.
	if err := os.WriteFile("AGENTS.md", []byte(got+"\nMore of ours.\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	empty := laraveltest.New(t, laravel.Options{Packages: []laravel.Package{admin.New(&admin.Panel{Prefix: "/admin"})}})
	empty.CommandArgs([]string{"skills:install"}).AssertSuccessful()
	got = readFile(t, "AGENTS.md")
	if strings.Contains(got, "shop-go") || !strings.Contains(got, "<!-- END skills:install -->\n\nMore of ours.\n") {
		t.Fatalf("AGENTS.md after the rerun:\n%s", got)
	}

	// --agents "" leaves the file alone; a broken block stops the command.
	if err := os.WriteFile("AGENTS.md", []byte("<!-- BEGIN skills:install: x -->\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	empty.CommandArgs([]string{"skills:install", "--agents", ""}).AssertSuccessful()
	empty.CommandArgs([]string{"skills:install"}).AssertFailed().AssertErrorOutputContains("end marker")
}

// A same-named skill of the app's own is not listed, and an empty --dir is the default.
func TestSkillsInstallDoesNotListTheAppsOwnSkill(t *testing.T) {
	client := skillsClient(t, fstest.MapFS{
		"shop-go/SKILL.md": {Data: []byte("---\nname: shop-go\ndescription: Builds shop pages.\n---\n")},
	})
	if err := os.MkdirAll(filepath.Join(".agents", "skills", "shop-go"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(".agents", "skills", "shop-go", "SKILL.md"), []byte("mine"), 0o644); err != nil {
		t.Fatal(err)
	}

	client.CommandArgs([]string{"skills:install", "--dir", ""}).AssertSuccessful()
	got := readFile(t, "AGENTS.md")
	if strings.Contains(got, "shop-go") || !strings.Contains(got, "tbtop-admin-go/SKILL.md") {
		t.Fatalf("AGENTS.md:\n%s", got)
	}
	if _, err := os.Stat("tbtop-admin-go"); err == nil {
		t.Fatal("an empty --dir wrote into the working directory")
	}
}
