package admin

import (
	"cmp"
	"context"
	"errors"
	goflag "flag"
	"fmt"
	"go/token"
	"os"
	"path/filepath"
	"slices"
	"strings"

	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/console"
	"go.laravel.com/db"

	"github.com/DiVotek/tbtop/packages/go/internal/scaffold"
)

// makeResourceCommand writes a model's list, create and edit pages into the
// app's panel package, read from the model's table (or, before its
// migration ran, from the model's struct). The output is plain app code:
// the module keeps no notion of a "resource".
type makeResourceCommand struct {
	table, group, dir string
	noNav, force      bool
}

func (*makeResourceCommand) Name() string { return "make:tbtop-resource" }

func (*makeResourceCommand) Description() string {
	return "Write admin list, create and edit pages for a model, from its database table"
}

func (*makeResourceCommand) Arguments() []laravel.Argument {
	return []laravel.Argument{{Name: "MODEL", Description: "The model's Go type in models/, such as Post", Required: true}}
}

func (c *makeResourceCommand) Flags(flags *goflag.FlagSet) {
	flags.StringVar(&c.table, "table", "", "The `table`, when it isn't the model's (Post's is posts)")
	flags.StringVar(&c.group, "group", "", "The navigation `group` of the list page")
	flags.StringVar(&c.dir, "dir", "panel", "The panel package's `folder`, relative to the app's root")
	flags.BoolVar(&c.noNav, "no-nav", false, "Leave the list page out of the navigation")
	flags.BoolVar(&c.force, "force", false, "Overwrite the pages file when it exists")
}

func (c *makeResourceCommand) Run(ctx context.Context, out *console.Console) error {
	// The raw argument too: Pascal turns the keyword func into the legal Func.
	name := scaffold.Pascal(out.Args[0])
	if name == "" || !token.IsIdentifier(name) || token.IsKeyword(name) || token.IsKeyword(out.Args[0]) {
		return console.Usagef("%q is not a Go type name; pass the model's type, such as Post", out.Args[0])
	}
	root := cmp.Or(config.From(ctx).App.BasePath, ".")
	module, err := scaffold.Module(root)
	if err != nil {
		return err
	}
	models, err := scaffold.Models(filepath.Join(root, "models"))
	if err != nil {
		return fmt.Errorf("reading models/: %w", err)
	}
	existing := scaffold.ModelNamed(models, name)
	table := c.table
	if table == "" && existing != nil {
		table = existing.Table
	}
	if table == "" {
		table = db.TableName(name)
	}

	res := &scaffold.Resource{Model: name, Table: table, Module: module, Group: c.group, NoNav: c.noNav, Existing: existing}
	res.Columns, err = tableColumns(ctx, table, models)
	if err != nil {
		return err
	}
	if res.Columns == nil {
		if existing == nil {
			return fmt.Errorf("no table %s in the database and no %s in models/: run its migration first", table, name)
		}
		out.Warnf("No table %s in the database: reading the columns from models.%s; the rules can't know about unique indexes or foreign keys.", table, name)
		res.Columns = existing.Columns()
	}
	linkRelations(res, existing)

	dir := filepath.Join(root, c.dir)
	pkg := filepath.Base(dir)
	if !token.IsIdentifier(pkg) || token.IsKeyword(pkg) {
		return console.Usagef("--dir %q: its last folder, %q, is not a Go package name; pass a folder such as panel", c.dir, pkg)
	}
	names := res.Names()
	pagesPath := filepath.Join(dir, names.File)
	modelPath := filepath.Join(root, "models", names.ModelFile)
	// Checked before anything is written, so a failed run leaves no half resource.
	if existing == nil {
		if _, err := os.Stat(modelPath); err == nil {
			return fmt.Errorf("models/%s exists but declares no %s; declare the model there or pass --table", names.ModelFile, name)
		}
	}
	written, err := scaffold.Write(pagesPath, res.PagesFile(pkg), c.force)
	if err != nil {
		return err
	}
	rel := filepath.ToSlash(filepath.Join(c.dir, names.File))
	if written == scaffold.Exists {
		return fmt.Errorf("%s exists already; --force overwrites it", rel)
	}
	out.Stepf("Written %s", rel)
	if existing == nil {
		outcome, err := scaffold.Write(modelPath, res.ModelFile(), false)
		if err != nil {
			return err
		}
		if outcome == scaffold.Written {
			out.Stepf("Written models/%s: the %s model of the %s table", names.ModelFile, name, table)
		} else {
			return fmt.Errorf("models/%s exists but declares no %s; declare the model there or pass --table", names.ModelFile, name)
		}
	}
	if err := listPages(dir, res.PageCalls()); err != nil {
		if !errors.Is(err, scaffold.ErrNotFound) {
			return err
		}
		out.Warnf("No admin.Panel{…} literal in %s: list %s in your panel's Pages.", c.dir, strings.Join(res.PageCalls(), ", "))
	} else {
		out.Stepf("Listed the pages in the panel's Pages")
	}
	for _, col := range res.Columns {
		if col.Kind == scaffold.KindJSON || col.Kind == scaffold.KindOther {
			if !slices.Contains(scaffold.Skipped, col.Name) && !col.Primary {
				out.Warnf("%s is a %s column: the form has a TODO for it.", col.Name, col.Kind)
			}
		}
	}
	out.Successf("Pages at /%s. Check the rules and labels, they are a starting point.", names.Path)

	return nil
}

// tableColumns reads the table from the default connection; nil when it is
// not there.
func tableColumns(ctx context.Context, table string, models map[string]*scaffold.Model) ([]scaffold.Column, error) {
	schema := db.From(ctx).Schema()
	ok, err := schema.HasTable(ctx, table)
	if err != nil {
		return nil, fmt.Errorf("reading the database: %w", err)
	}
	if !ok {
		return nil, nil
	}
	infos, err := schema.Columns(ctx, table)
	if err != nil {
		return nil, err
	}
	indexes, err := schema.Indexes(ctx, table)
	if err != nil {
		return nil, err
	}
	keys, err := schema.ForeignKeys(ctx, table)
	if err != nil {
		return nil, err
	}
	columns := make([]scaffold.Column, 0, len(infos))
	for _, info := range infos {
		kind, length := scaffold.KindOf(info.Type)
		col := scaffold.Column{
			Name: info.Name, Kind: kind, Length: length, Nullable: info.Nullable,
			HasDefault: info.Default != nil, AutoIncrement: info.AutoIncrement,
		}
		for _, index := range indexes {
			if len(index.Columns) == 1 && index.Columns[0] == info.Name {
				col.Primary = col.Primary || index.Primary
				col.Unique = col.Unique || index.Unique && !index.Primary
			}
		}
		for _, key := range keys {
			if len(key.Columns) == 1 && key.Columns[0] == info.Name && len(key.ForeignColumns) == 1 {
				if col.Foreign, err = foreign(ctx, key.ForeignTable, key.ForeignColumns[0], models); err != nil {
					return nil, err
				}
			}
		}
		columns = append(columns, col)
	}

	return columns, nil
}

func foreign(ctx context.Context, table, column string, models map[string]*scaffold.Model) (*scaffold.Foreign, error) {
	f := &scaffold.Foreign{Table: table, Column: column, Label: column}
	if m := models[table]; m != nil {
		f.Model = m.Name
	}
	infos, err := db.From(ctx).Schema().Columns(ctx, table)
	if err != nil {
		return nil, fmt.Errorf("reading the columns of %s: %w", table, err)
	}
	for _, candidate := range []string{"name", "title", "email", "label", "slug"} {
		if slices.ContainsFunc(infos, func(i db.ColumnInfo) bool { return i.Name == candidate }) {
			f.Label = candidate

			break
		}
	}

	return f, nil
}

// linkRelations names the belongs_to field each key column shows through:
// the existing model's, or the one ModelFile writes.
func linkRelations(res *scaffold.Resource, existing *scaffold.Model) {
	for i := range res.Columns {
		f := res.Columns[i].Foreign
		if f == nil || f.Model == "" {
			continue
		}
		if existing != nil {
			f.Relation = existing.Relation(res.Columns[i].Name)
		} else if strings.HasSuffix(res.Columns[i].Name, "_id") {
			f.Relation = strings.TrimSuffix(res.Columns[i].Name, "_id")
		}
	}
}

// listPages appends the page constructors to Pages of the admin.Panel
// literal in the panel package's files.
func listPages(dir string, calls []string) error {
	entries, err := os.ReadDir(dir)
	if err != nil {
		return fmt.Errorf("%s: %w", dir, scaffold.ErrNotFound)
	}
	for _, e := range entries {
		if e.IsDir() || !strings.HasSuffix(e.Name(), ".go") || strings.HasSuffix(e.Name(), "_test.go") {
			continue
		}
		file, err := scaffold.Open(filepath.Join(dir, e.Name()))
		if err != nil {
			return err
		}
		if !file.Contains("admin.Panel{") {
			continue
		}
		for _, call := range calls {
			if err := file.AppendToField("admin.Panel", "Pages", "[]*admin.Page", call); err != nil {
				return err
			}
		}
		_, err = file.Save()

		return err
	}

	return scaffold.ErrNotFound
}
