package main

import (
	"bytes"
	"errors"
	"flag"
	"fmt"
	"go/ast"
	"go/parser"
	"go/token"
	"io"
	"os"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"text/template"

	"github.com/DiVotek/tbtop/packages/go/internal/scaffold"
)

const (
	adminImport     = "github.com/DiVotek/tbtop/packages/go/admin"
	adminauthImport = "github.com/DiVotek/tbtop/packages/go/admin/adminauth"
	laravelImport   = "go.laravel.com"
)

type installOptions struct {
	Auth, TwoFactor, Media, Force bool
	Prefix                        string
}

// prefixPattern is a panel prefix: URL path segments of letters, digits, '-' and '_'.
var prefixPattern = regexp.MustCompile(`^(/[A-Za-z0-9_-]+)+$`)

func parseInstall(args []string) (installOptions, error) {
	flags := flag.NewFlagSet("install", flag.ContinueOnError)
	flags.SetOutput(io.Discard)
	noAuth := flags.Bool("no-auth", false, "")
	opts := installOptions{}
	flags.BoolVar(&opts.TwoFactor, "2fa", false, "")
	flags.BoolVar(&opts.Media, "media", false, "")
	flags.BoolVar(&opts.Force, "force", false, "")
	flags.StringVar(&opts.Prefix, "prefix", "/admin", "")
	if err := flags.Parse(args); err != nil {
		return opts, fmt.Errorf("%w\n\n%s", err, usage)
	}
	if flags.NArg() > 0 {
		return opts, fmt.Errorf("unexpected argument %q\n\n%s", flags.Arg(0), usage)
	}
	opts.Auth = !*noAuth
	if opts.TwoFactor && !opts.Auth {
		return opts, errors.New("--2fa signs in through the panel's pages: drop --no-auth")
	}
	opts.Prefix = "/" + strings.Trim(opts.Prefix, "/")
	if opts.Prefix == "/" {
		return opts, errors.New("--prefix can't be the site root: the panel needs a path of its own, such as /admin")
	}
	if !prefixPattern.MatchString(opts.Prefix) {
		return opts, fmt.Errorf("--prefix %q is not a URL path of letters, digits, '-' and '_', such as /admin", opts.Prefix)
	}

	return opts, nil
}

// report is what install did, file by file, and what is left to the developer.
type report struct {
	files []fileOutcome
	warns []string
	steps []string
}

type fileOutcome struct {
	path    string
	outcome scaffold.Outcome
}

func (r *report) add(path string, outcome scaffold.Outcome) {
	for i, f := range r.files {
		if f.path == path {
			if outcome == scaffold.Changed {
				r.files[i].outcome = outcome
			}

			return
		}
	}
	r.files = append(r.files, fileOutcome{path, outcome})
}

func (r *report) print(out io.Writer) {
	for _, f := range r.files {
		switch f.outcome {
		case scaffold.Written:
			fmt.Fprintf(out, "  Written:   %s\n", f.path)
		case scaffold.Changed:
			fmt.Fprintf(out, "  Updated:   %s\n", f.path)
		case scaffold.Exists:
			fmt.Fprintf(out, "  Exists, left untouched: %s (--force overwrites it)\n", f.path)
		case scaffold.Unchanged:
			fmt.Fprintf(out, "  Already set up: %s\n", f.path)
		}
	}
	for _, w := range r.warns {
		fmt.Fprintf(out, "\n  ! %s\n", w)
	}
	fmt.Fprintln(out, "\nNext:")
	for i, step := range r.steps {
		fmt.Fprintf(out, "  %d. %s\n", i+1, step)
	}
}

type installData struct {
	installOptions
	Module    string
	UserModel bool
}

func install(dir string, opts installOptions) (*report, error) {
	module, err := scaffold.Module(dir)
	if err != nil {
		return nil, err
	}
	bootstrap := filepath.Join(dir, "bootstrap", "app.go")
	if _, err := os.Stat(bootstrap); err != nil {
		return nil, errors.New("no bootstrap/app.go: run this from the root of a Laravel for Go app")
	}
	data := installData{installOptions: opts, Module: module, UserModel: hasUserModel(filepath.Join(dir, "models"))}
	rep := &report{}
	if !data.UserModel {
		rep.warns = append(rep.warns, "No models.User (with Name, Email, Password and EmailVerifiedAt) and CurrentUser in models/: panel/panel.go (Panel.User and the sign-in package) and commands/admin_user.go use them, so the app won't build until they use your own user type.")
	}

	files := map[string]*template.Template{
		filepath.Join("panel", "panel.go"):         panelTemplate,
		filepath.Join("panel", "dashboard.go"):     dashboardTemplate,
		filepath.Join("commands", "admin_user.go"): adminUserTemplate,
	}
	for _, rel := range []string{filepath.Join("panel", "panel.go"), filepath.Join("panel", "dashboard.go"), filepath.Join("commands", "admin_user.go")} {
		if rel == filepath.Join("commands", "admin_user.go") && !opts.Auth {
			continue
		}
		var buf bytes.Buffer
		if err := files[rel].Execute(&buf, data); err != nil {
			return nil, err
		}
		outcome, err := scaffold.Write(filepath.Join(dir, rel), buf.Bytes(), opts.Force)
		if err != nil {
			return nil, err
		}
		rep.add(filepath.ToSlash(rel), outcome)
	}

	if err := wireBootstrap(bootstrap, module, rep); err != nil {
		return nil, err
	}
	if opts.Auth {
		if err := wireList(filepath.Join(dir, "commands", "commands.go"), "All", "&AdminUser{}", "", "", rep,
			"List &AdminUser{} in your commands (commands/commands.go has no All list)."); err != nil {
			return nil, err
		}
	}
	migrations := filepath.Join(dir, "database", "migrations", "migrations.go")
	if opts.TwoFactor {
		if err := wireList(migrations, "All", "adminauth.TwoFactorMigration", adminauthImport, "", rep,
			"List adminauth.TwoFactorMigration in your migrations (database/migrations/migrations.go has no All list)."); err != nil {
			return nil, err
		}
	}
	if opts.Media {
		if err := wireList(migrations, "All", "admin.MediaMigration", adminImport, "", rep,
			"List admin.MediaMigration in your migrations (database/migrations/migrations.go has no All list)."); err != nil {
			return nil, err
		}
	}

	rep.steps = append(rep.steps, "go mod tidy")
	rep.steps = append(rep.steps, "go run . migrate")
	if opts.Auth {
		rep.steps = append(rep.steps, "go run . admin:user --email you@example.com   (asks for the name and the password)")
	} else {
		rep.steps = append(rep.steps, "Panel.LoginPath in panel/panel.go is where guests are sent: point it at your sign-in page.")
	}
	rep.steps = append(rep.steps, "Start the app and open "+opts.Prefix+". `go run . make:tbtop-resource Post` writes list, create and edit pages for a model.")

	return rep, nil
}

func wireBootstrap(path, module string, rep *report) error {
	file, err := scaffold.Open(path)
	if err != nil {
		return err
	}
	file.Module = module
	laravel := importName(file.Source(), laravelImport, "laravel")
	if err := file.Import(adminImport, ""); err != nil {
		return err
	}
	if err := file.Import(module+"/panel", ""); err != nil {
		return err
	}
	err = file.AppendToField(laravel+".Options", "Packages", "[]"+laravel+".Package", "admin.New(panel.Admin())")
	if errors.Is(err, scaffold.ErrNotFound) {
		rep.warns = append(rep.warns, "bootstrap/app.go has no "+laravel+".Options{…} literal: list admin.New(panel.Admin()) in your app's Packages.")

		return nil
	}
	if err != nil {
		return err
	}

	return save(file, "bootstrap/app.go", rep)
}

// relPath is path from the app's root, for the report: the last segments
// after bootstrap/, commands/ or database/.
func relPath(path string) string {
	slashed := filepath.ToSlash(path)
	for _, root := range []string{"database/", "commands/", "bootstrap/", "panel/"} {
		if i := strings.LastIndex(slashed, "/"+root); i >= 0 {
			return slashed[i+1:]
		}
		if strings.HasPrefix(slashed, root) {
			return slashed
		}
	}

	return slashed
}

func wireList(path, variable, item, importPath, importName string, rep *report, missing string) error {
	file, err := scaffold.Open(path)
	if errors.Is(err, os.ErrNotExist) {
		rep.warns = append(rep.warns, missing)

		return nil
	}
	if err != nil {
		return err
	}
	if err := file.AppendToVar(variable, item); errors.Is(err, scaffold.ErrNotFound) {
		rep.warns = append(rep.warns, missing)

		return nil
	} else if err != nil {
		return err
	}
	if importPath != "" {
		if err := file.Import(importPath, importName); err != nil {
			return err
		}
	}
	return save(file, relPath(path), rep)
}

func save(file *scaffold.File, rel string, rep *report) error {
	outcome, err := file.Save()
	if err != nil {
		return err
	}
	rep.add(rel, outcome)

	return nil
}

// importName is the name the file uses for the package at path, or fallback.
func importName(src []byte, path, fallback string) string {
	file, err := parser.ParseFile(token.NewFileSet(), "", src, parser.ImportsOnly)
	if err != nil {
		return fallback
	}
	for _, spec := range file.Imports {
		if p, _ := strconv.Unquote(spec.Path.Value); p == path && spec.Name != nil {
			return spec.Name.Name
		}
	}

	return fallback
}

// hasUserModel reports whether models/ declares a User type and the
// CurrentUser helper the Laravel for Go skeleton ships.
// userFields are the User fields the generated admin:user command sets.
var userFields = []string{"Name", "Email", "Password", "EmailVerifiedAt"}

// hasFields reports whether t is a struct declaring every one of names.
func hasFields(t *ast.TypeSpec, names []string) bool {
	st, ok := t.Type.(*ast.StructType)
	if !ok {
		return false
	}
	found := map[string]bool{}
	for _, f := range st.Fields.List {
		for _, n := range f.Names {
			found[n.Name] = true
		}
	}
	for _, name := range names {
		if !found[name] {
			return false
		}
	}

	return true
}

func hasUserModel(dir string) bool {
	entries, err := os.ReadDir(dir)
	if err != nil {
		return false
	}
	var user, current bool
	for _, e := range entries {
		if !strings.HasSuffix(e.Name(), ".go") || strings.HasSuffix(e.Name(), "_test.go") {
			continue
		}
		file, err := parser.ParseFile(token.NewFileSet(), filepath.Join(dir, e.Name()), nil, 0)
		if err != nil {
			continue
		}
		for _, decl := range file.Decls {
			switch d := decl.(type) {
			case *ast.GenDecl:
				for _, spec := range d.Specs {
					if t, ok := spec.(*ast.TypeSpec); ok && t.Name.Name == "User" {
						user = hasFields(t, userFields)
					}
				}
			case *ast.FuncDecl:
				if d.Recv == nil && d.Name.Name == "CurrentUser" {
					current = true
				}
			}
		}
	}

	return user && current
}
