package scaffold

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func edit(t *testing.T, src string, change func(f *File) error) string {
	t.Helper()
	path := filepath.Join(t.TempDir(), "file.go")
	if err := os.WriteFile(path, []byte(src), 0o644); err != nil {
		t.Fatal(err)
	}
	f, err := Open(path)
	if err != nil {
		t.Fatal(err)
	}
	f.Module = "app"
	if err := change(f); err != nil {
		t.Fatal(err)
	}
	if _, err := f.Save(); err != nil {
		t.Fatal(err)
	}
	out, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}

	return string(out)
}

func TestBootstrapGetsThePackageAndImports(t *testing.T) {
	src, err := os.ReadFile("testdata/bootstrap.go.txt")
	if err != nil {
		t.Fatal(err)
	}
	wire := func(f *File) error {
		if err := f.Import("github.com/DiVotek/tbtop/packages/go/admin", ""); err != nil {
			return err
		}
		if err := f.Import("app/panel", ""); err != nil {
			return err
		}

		return f.AppendToField("laravel.Options", "Packages", "[]laravel.Package", "admin.New(panel.Admin())")
	}
	once := edit(t, string(src), wire)
	for _, want := range []string{
		"\t\"github.com/DiVotek/tbtop/packages/go/admin\"\n\tlaravel \"go.laravel.com\"",
		"\t\"app/models\"\n\t\"app/panel\"\n\t\"app/resources\"",
		"Packages: []laravel.Package{admin.New(panel.Admin())},",
	} {
		if !strings.Contains(once, want) {
			t.Errorf("missing %q in:\n%s", want, once)
		}
	}
	if twice := edit(t, once, wire); twice != once {
		t.Errorf("a second run changed the file:\n%s", twice)
	}
}

func TestAppendToAnExistingList(t *testing.T) {
	src := `package bootstrap

func Options() laravel.Options {
	return laravel.Options{
		Packages: []laravel.Package{
			other.New(), // a comment stays
		},
	}
}
`
	got := edit(t, src, func(f *File) error {
		return f.AppendToField("laravel.Options", "Packages", "[]laravel.Package", "admin.New(panel.Admin())")
	})
	want := "\t\t\tother.New(), // a comment stays\n\t\t\tadmin.New(panel.Admin()),\n\t\t},"
	if !strings.Contains(got, want) {
		t.Errorf("want %q in:\n%s", want, got)
	}

	oneLine := edit(t, "package p\n\nvar x = T{Pages: []*P{a()}}\n", func(f *File) error {
		return f.AppendToField("T", "Pages", "[]*P", "b()")
	})
	if !strings.Contains(oneLine, "Pages: []*P{a(), b()}") {
		t.Errorf("one-line list: %s", oneLine)
	}
}

func TestAppendToVarAndSingleImport(t *testing.T) {
	src := "package commands\n\nimport laravel \"go.laravel.com\"\n\nvar All = []laravel.Command{\n\t&Inspire{},\n}\n"
	got := edit(t, src, func(f *File) error {
		if err := f.AppendToVar("All", "&AdminUser{}"); err != nil {
			return err
		}

		return f.Import("github.com/DiVotek/tbtop/packages/go/admin", "")
	})
	for _, want := range []string{"\t&Inspire{},\n\t&AdminUser{},\n}", "import (\n\t\"github.com/DiVotek/tbtop/packages/go/admin\"\n\tlaravel \"go.laravel.com\"\n)"} {
		if !strings.Contains(got, want) {
			t.Errorf("missing %q in:\n%s", want, got)
		}
	}
}

func TestMissingTargetsAreErrNotFound(t *testing.T) {
	path := filepath.Join(t.TempDir(), "f.go")
	_ = os.WriteFile(path, []byte("package p\n\nvar All = load()\n"), 0o644)
	f, _ := Open(path)
	if err := f.AppendToVar("All", "x"); err == nil || !strings.Contains(err.Error(), "not a list literal") {
		t.Errorf("AppendToVar on a call: %v", err)
	}
	if err := f.AppendToField("admin.Panel", "Pages", "[]*admin.Page", "x()"); err == nil {
		t.Error("AppendToField without the literal: no error")
	}
}

func TestWriteKeepsExistingFiles(t *testing.T) {
	path := filepath.Join(t.TempDir(), "dir", "a.go")
	if outcome, err := Write(path, []byte("package a\nvar X=1\n"), false); err != nil || outcome != Written {
		t.Fatalf("first write: %v %v", outcome, err)
	}
	if outcome, _ := Write(path, []byte("package a\n"), false); outcome != Exists {
		t.Errorf("second write without force: %v", outcome)
	}
	got, _ := os.ReadFile(path)
	if string(got) != "package a\n\nvar X = 1\n" {
		t.Errorf("not gofmt'd or overwritten: %q", got)
	}
	if _, err := Write(path, []byte("package a\nfunc {"), true); err == nil {
		t.Error("source that does not parse was written")
	}
}

func TestModuleReadsGoMod(t *testing.T) {
	dir := t.TempDir()
	_ = os.WriteFile(filepath.Join(dir, "go.mod"), []byte("// x\nmodule example.com/shop\n\ngo 1.27\n"), 0o644)
	if got, err := Module(dir); err != nil || got != "example.com/shop" {
		t.Errorf("Module = %q, %v", got, err)
	}
	if _, err := Module(t.TempDir()); err == nil {
		t.Error("no go.mod: no error")
	}
}
