package scaffold

import (
	"fmt"
	"slices"
	"strconv"
	"strings"

	"go.laravel.com/str"
)

// Skipped are bookkeeping and secret columns every app shares: never a form
// field or a table column (PHP's make:tbtop-resource skips the same).
var Skipped = []string{"created_at", "updated_at", "deleted_at", "password", "remember_token", "email_verified_at"}

const visibleColumns = 6

// Resource is a model's admin pages: a list, a create and an edit page.
type Resource struct {
	// Model is the Go type in the app's models package: Post.
	Model string
	Table string
	// Module is the app's module path, for the models import.
	Module  string
	Columns []Column
	// Group is the nav group, "" for none; NoNav leaves the list page out
	// of the navigation.
	Group string
	NoNav bool
	// Existing is the app's model for Table, nil when the generator writes
	// one: its belongs_to fields name the relation columns.
	Existing *Model
}

// Names are the identifiers a resource's code uses.
type Names struct {
	One, Many         string // post, posts: Go identifiers
	Path, Param       string // posts, post: URL path and its route param
	Route             string // posts: the list page's route name
	Label, LabelOne   string // Posts, post
	File, ModelFile   string // posts.go, post.go
	Input, InputValue string // PostInput, in
}

// Names derives the identifiers from the model name.
func (r *Resource) Names() Names {
	many := str.Plural(r.Model)

	return Names{
		One: Camel(r.Model), Many: Camel(many),
		Path: Kebab(many), Param: Snake(r.Model), Route: Kebab(many),
		Label: Headline(many), LabelOne: strings.ToLower(Headline(r.Model)),
		File: Snake(many) + ".go", ModelFile: Snake(r.Model) + ".go",
		Input: r.Model + "Input", InputValue: "in",
	}
}

// PageCalls are the page constructors the panel lists, in order.
func (r *Resource) PageCalls() []string {
	n := r.Names()

	return []string{n.Many + "Page()", n.One + "CreatePage()", n.One + "EditPage()"}
}

func (r *Resource) formColumns() []Column {
	var out []Column
	for _, c := range r.Columns {
		if c.Primary || c.AutoIncrement || slices.Contains(Skipped, c.Name) {
			continue
		}
		out = append(out, c)
	}

	return out
}

func (r *Resource) has(name string) bool {
	return slices.ContainsFunc(r.Columns, func(c Column) bool { return c.Name == name })
}

func (r *Resource) key() string {
	for _, c := range r.Columns {
		if c.Primary {
			return c.Name
		}
	}

	return "id"
}

// inputType is the form struct's Go type for a column, "" for none.
func inputType(c Column) string {
	var t string
	switch c.Kind {
	case KindString, KindText, KindTime:
		t = "string"
	case KindInteger:
		t = "int64"
	case KindDecimal:
		t = "float64"
	case KindBoolean:
		return "bool"
	case KindDate, KindDatetime:
		t = "time.Time"
	default:
		return ""
	}
	if c.Nullable {
		return "*" + t
	}

	return t
}

// PagesFile is the Go source of panel/<many>.go.
func (r *Resource) PagesFile(pkg string) []byte {
	n := r.Names()
	w := &writer{}
	fields := r.formColumns()
	usesTime := r.has("created_at") || r.has("updated_at") ||
		slices.ContainsFunc(fields, func(c Column) bool { return strings.HasSuffix(inputType(c), "time.Time") })
	softDeletes := r.has("deleted_at")

	w.line("package %s", pkg)
	w.line("")
	w.line("import (")
	if usesTime {
		w.line(`"time"`)
		w.line("")
	}
	w.line(`"github.com/DiVotek/tbtop/packages/go/admin"`)
	if softDeletes {
		w.line(`"go.laravel.com/date"`)
	}
	w.line(`"go.laravel.com/db"`)
	w.line(`"go.laravel.com/model"`)
	w.line("")
	w.line(`"%s/models"`, r.Module)
	w.line(")")
	w.line("")

	r.writeInput(w, n, fields)
	r.writeList(w, n, softDeletes)
	r.writeCreate(w, n)
	r.writeEdit(w, n)
	r.writeForm(w, n, fields)
	r.writeDeletes(w, n, softDeletes)

	return w.bytes()
}

func (r *Resource) writeInput(w *writer, n Names, fields []Column) {
	w.line("// %s is what the %s form submits.", n.Input, n.LabelOne)
	w.line("type %s struct {", n.Input)
	for _, c := range fields {
		if t := inputType(c); t != "" {
			w.line("%s %s `json:%q`", Pascal(c.Name), t, c.Name)
		}
	}
	w.line("}")
	w.line("")
	w.line("// values are the input as columns.")
	w.line("func (in %s) values() db.Values {", n.Input)
	w.line("return db.Values{")
	for _, c := range fields {
		if inputType(c) != "" {
			w.line("%q: in.%s,", c.Name, Pascal(c.Name))
		}
	}
	w.line("}")
	w.line("}")
	w.line("")
}

func (r *Resource) writeList(w *writer, n Names, softDeletes bool) {
	w.line("func %sPage() *admin.Page {", n.Many)
	w.line("return &admin.Page{")
	w.line("Path: %q,", n.Path)
	w.line("Title: %q,", n.Label)
	if !r.NoNav {
		group := ""
		if r.Group != "" {
			group = fmt.Sprintf(", Group: %q", r.Group)
		}
		w.line("Nav: &admin.NavEntry{Label: %q, Icon: \"file-text\"%s},", n.Label, group)
	}
	w.line("View: func(s *admin.S, page *admin.PageCtx) (admin.Node, error) {")
	w.line("table := s.TableFor[models.%s]().", r.Model)
	w.line("Columns(")
	shown := 0
	for _, c := range r.Columns {
		if line := r.tableColumn(c, &shown); line != "" {
			w.line("%s,", line)
		}
	}
	w.line(").")
	w.line("DefaultSort(%q, \"desc\").", r.key())
	w.line("RecordURL(func(%s models.%s) string { return page.URL(%q, %s.%s) }).", n.One, r.Model, n.Route+".edit", n.One, Pascal(r.key()))
	w.line("HeaderActions(s.Action(\"create\").Label(%q).Icon(\"plus\").URL(page.URL(%q))).", "New "+n.LabelOne, n.Route+".new")
	w.line("RowActions(s.RowAction(\"delete\", delete%s).Label(\"Delete\").Color(\"danger\").", r.Model)
	w.line("Confirm(%q, %q)).", "Delete this "+n.LabelOne+"?", deleteNote(softDeletes))
	w.line("BulkActions(s.BulkAction(\"delete-selected\", bulkDelete%s).Label(\"Delete selected\").Color(\"danger\").", str.Plural(r.Model))
	w.line("Confirm(%q, %q))", "Delete the selected "+strings.ToLower(n.Label)+"?", bulkDeleteNote(softDeletes))
	if softDeletes {
		w.line("")
		w.line("// Trashed and All tabs, with restore and force delete.")
		w.line("return s.SoftDeletes(table, admin.SQLSoftDeletes{Table: %q}), nil", r.Table)
	} else {
		w.line("")
		w.line("return table, nil")
	}
	w.line("},")
	w.line("}")
	w.line("}")
	w.line("")
}

func bulkDeleteNote(soft bool) string {
	if soft {
		return "They move to the Trashed tab."
	}

	return "This can't be undone."
}

func deleteNote(soft bool) string {
	if soft {
		return "It moves to the Trashed tab."
	}

	return "This can't be undone."
}

// tableColumn is the admin.Col chain for a column, "" when it has none.
func (r *Resource) tableColumn(c Column, shown *int) string {
	if slices.Contains([]string{"password", "remember_token", "deleted_at"}, c.Name) {
		return ""
	}
	name, label := c.Name, Headline(c.Name)
	var tail string
	switch {
	case c.Primary:
		tail = ".Sortable()"
		label = "ID"
	case c.Foreign != nil:
		label = Headline(strings.TrimSuffix(c.Name, "_id"))
		if c.Foreign.Relation != "" {
			name = c.Foreign.Relation + "." + c.Foreign.Label
			tail = ".Sortable().Searchable()"
		} else {
			tail = ".Sortable()"
		}
	case c.Kind == KindString:
		tail = ".Sortable().Searchable()"
	case c.Kind == KindInteger || c.Kind == KindDecimal:
		tail = ".Number().Sortable()"
	case c.Kind == KindBoolean:
		tail = ".Boolean()"
	case c.Kind == KindDate:
		tail = ".Date().Sortable()"
	case c.Kind == KindDatetime:
		tail = ".Datetime().Sortable()"
	case c.Kind == KindTime:
		tail = ".Time()"
	case c.Kind == KindText:
		tail = ".Toggleable(true, true)"
	default:
		return ""
	}
	hidden := c.Kind != KindText && (c.Name == "created_at" || c.Name == "updated_at" || *shown >= visibleColumns)
	if hidden {
		tail += ".Toggleable(true, true)"
	} else if c.Kind != KindText {
		*shown++
	}

	return fmt.Sprintf("admin.Col(%q).Label(%q)%s", name, label, tail)
}

func (r *Resource) writeCreate(w *writer, n Names) {
	w.line("func %sCreatePage() *admin.Page {", n.One)
	w.line("return &admin.Page{")
	w.line("Path: %q,", n.Path+"/new")
	w.line("Title: %q,", "New "+n.LabelOne)
	w.line("Breadcrumbs: func(page *admin.PageCtx) []admin.Crumb {")
	w.line("return []admin.Crumb{{Label: %q, URL: page.URL(%q)}, {Label: \"New\"}}", n.Label, n.Route)
	w.line("},")
	w.line("View: func(s *admin.S, page *admin.PageCtx) (admin.Node, error) {")
	w.line("return %sForm(s, page, nil).OnSubmit(func(ctx *admin.ActionCtx, in %s) (admin.Outcome, error) {", n.One, n.Input)
	w.line("values := in.values()")
	switch {
	case r.has("created_at") && r.has("updated_at"):
		w.line("values[\"created_at\"], values[\"updated_at\"] = time.Now(), time.Now()")
	case r.has("created_at"):
		w.line("values[\"created_at\"] = time.Now()")
	case r.has("updated_at"):
		w.line("values[\"updated_at\"] = time.Now()")
	}
	w.line("id, err := db.Table(%q).InsertGetID(ctx, values)", r.Table)
	w.line("if err != nil {")
	w.line("return nil, err")
	w.line("}")
	w.line("")
	w.line("return admin.NewEffects().Notify(%q).Redirect(ctx.URL(%q, id)), nil", Headline(r.Model)+" created.", n.Route+".edit")
	w.line("}), nil")
	w.line("},")
	w.line("}")
	w.line("}")
	w.line("")
}

func (r *Resource) writeEdit(w *writer, n Names) {
	w.line("func %sEditPage() *admin.Page {", n.One)
	w.line("return &admin.Page{")
	w.line("Path: %q,", n.Path+"/{"+n.Param+"}/edit")
	w.line("Title: %q,", "Edit "+n.LabelOne)
	w.line("Breadcrumbs: func(page *admin.PageCtx) []admin.Crumb {")
	w.line("return []admin.Crumb{{Label: %q, URL: page.URL(%q)}, {Label: \"Edit\"}}", n.Label, n.Route)
	w.line("},")
	w.line("View: func(s *admin.S, page *admin.PageCtx) (admin.Node, error) {")
	w.line("%s, err := model.Find[models.%s](page, page.Params[%q])", n.One, r.Model, n.Param)
	w.line("if err != nil {")
	w.line("return nil, err")
	w.line("}")
	w.line("")
	w.line("return %sForm(s, page, %s.%s).Record(%s).OnSubmit(func(ctx *admin.ActionCtx, in %s) (admin.Outcome, error) {", n.One, n.One, Pascal(r.key()), n.One, n.Input)
	w.line("if err := model.Update(ctx, &%s, in.values()); err != nil {", n.One)
	w.line("return nil, err")
	w.line("}")
	w.line("")
	w.line("return admin.NewEffects().Notify(%q), nil", Headline(r.Model)+" saved.")
	w.line("}), nil")
	w.line("},")
	w.line("}")
	w.line("}")
	w.line("")
}

func (r *Resource) writeForm(w *writer, n Names, fields []Column) {
	uniques := slices.ContainsFunc(fields, func(c Column) bool { return c.Unique && inputType(c) != "" })
	w.line("// %sForm is the create and edit form; id is the edited %s's key, nil on", n.One, n.LabelOne)
	if uniques {
		w.line("// create, and keeps its own values out of the unique checks.")
	} else {
		w.line("// create.")
	}
	idName := "id"
	if !uniques {
		idName = "_"
	}
	w.line("func %sForm(s *admin.S, page *admin.PageCtx, %s any) *admin.FormBuilder {", n.One, idName)
	if uniques {
		w.line("ignore := \"\"")
		w.line("if id != nil {")
		w.line("ignore = \",\" + admin.ToString(id) + \",%s\"", r.key())
		w.line("}")
	}
	w.line("")
	w.line("return s.FormFor[%s](%q,", n.Input, n.One)
	w.line("s.Section(")
	for _, c := range fields {
		switch {
		case inputType(c) == "":
			w.line("// TODO %s: a %s column; pick a field for it (key-value, repeater, tags…) and add it to %s.", c.Name, c.Kind, n.Input)
		default:
			w.line("%s,", r.field(c))
		}
	}
	w.line("),")
	w.line("s.SaveCancel(page.URL(%q)),", n.Route)
	w.line(")")
	w.line("}")
	w.line("")
}

// field is the field builder chain for a column.
func (r *Resource) field(c Column) string {
	name := c.Name
	base, label, rules := r.fieldBase(c)
	chain := base + fmt.Sprintf(".Label(%q)", label)
	if !c.Nullable && !c.HasDefault && c.Kind != KindBoolean {
		chain += ".Required()"
	}
	if c.Nullable {
		rules = append([]string{"nullable"}, rules...)
	}
	quoted := make([]string, len(rules))
	for i, rule := range rules {
		quoted[i] = strconv.Quote(rule)
	}
	if c.Unique {
		quoted = append(quoted, strconv.Quote("unique:"+r.Table+","+name)+"+ignore")
	}
	if len(quoted) > 0 {
		chain += ".Rules(" + strings.Join(quoted, ", ") + ")"
	}

	return chain
}

// fieldBase is a column's field constructor, its label and the rules its kind
// implies, before nullable and unique.
func (r *Resource) fieldBase(c Column) (base, label string, rules []string) {
	name := c.Name
	label = Headline(name)
	switch {
	case c.Foreign != nil && c.Foreign.Model != "":
		label = Headline(strings.TrimSuffix(name, "_id"))
		base = fmt.Sprintf("s.Relation(%q).Searchable().From(model.Query[models.%s](), %q)", name, c.Foreign.Model, c.Foreign.Label)
	case c.Foreign != nil:
		label = Headline(strings.TrimSuffix(name, "_id"))
		base = fmt.Sprintf("s.Number(%q)", name)
		rules = append(rules, "integer", "exists:"+c.Foreign.Table+","+c.Foreign.Column)
	case name == "slug" && c.Kind == KindString && r.slugSource() != "":
		base = fmt.Sprintf("s.Slug(%q).FromField(%q)", name, r.slugSource())
		rules = append(rules, maxRule(c))
	case c.Kind == KindString:
		base = fmt.Sprintf("s.Text(%q)", name)
		if strings.Contains(name, "email") {
			rules = append(rules, "email")
		}
		rules = append(rules, maxRule(c))
	case c.Kind == KindText:
		base = fmt.Sprintf("s.Textarea(%q)", name)
	case c.Kind == KindInteger:
		base = fmt.Sprintf("s.Number(%q)", name)
		rules = append(rules, "integer")
	case c.Kind == KindDecimal:
		base = fmt.Sprintf("s.Number(%q)", name)
		rules = append(rules, "numeric")
	case c.Kind == KindBoolean:
		base = fmt.Sprintf("s.Boolean(%q)", name)
	case c.Kind == KindDate:
		base = fmt.Sprintf("s.Date(%q)", name)
	case c.Kind == KindDatetime:
		base = fmt.Sprintf("s.Datetime(%q)", name)
	case c.Kind == KindTime:
		base = fmt.Sprintf("s.Time(%q)", name)
	}

	return base, label, rules
}

func maxRule(c Column) string {
	if c.Length > 0 {
		return "max:" + strconv.Itoa(c.Length)
	}

	return "max:255"
}

func (r *Resource) slugSource() string {
	for _, candidate := range []string{"title", "name"} {
		for _, c := range r.Columns {
			if c.Name == candidate && c.Kind == KindString {
				return candidate
			}
		}
	}

	return ""
}

func (r *Resource) writeDeletes(w *writer, n Names, softDeletes bool) {
	many := str.Plural(r.Model)
	if softDeletes {
		w.line("// Deletes are soft: the Trashed tab restores or force-deletes them.")
		w.line("func delete%s(ctx *admin.ActionCtx, %s models.%s) (*admin.Effects, error) {", r.Model, n.One, r.Model)
		w.line("if err := model.Update(ctx, &%s, db.Values{\"deleted_at\": date.Now(ctx)}); err != nil {", n.One)
		w.line("return nil, err")
		w.line("}")
		w.line("")
		w.line("return admin.NewEffects().Notify(%q).RefreshTable(), nil", Headline(r.Model)+" deleted.")
		w.line("}")
		w.line("")
		w.line("func bulkDelete%s(ctx *admin.ActionCtx, %s *model.Builder[models.%s]) (*admin.Effects, error) {", many, n.Many, r.Model)
		w.line("if _, err := %s.Update(ctx, db.Values{\"deleted_at\": date.Now(ctx)}); err != nil {", n.Many)
	} else {
		w.line("func delete%s(ctx *admin.ActionCtx, %s models.%s) (*admin.Effects, error) {", r.Model, n.One, r.Model)
		w.line("if err := model.Delete(ctx, &%s); err != nil {", n.One)
		w.line("return nil, err")
		w.line("}")
		w.line("")
		w.line("return admin.NewEffects().Notify(%q).RefreshTable(), nil", Headline(r.Model)+" deleted.")
		w.line("}")
		w.line("")
		w.line("func bulkDelete%s(ctx *admin.ActionCtx, %s *model.Builder[models.%s]) (*admin.Effects, error) {", many, n.Many, r.Model)
		w.line("if _, err := %s.Delete(ctx); err != nil {", n.Many)
	}
	w.line("return nil, err")
	w.line("}")
	w.line("")
	w.line("return admin.NewEffects().Notify(%q).RefreshTable(), nil", Headline(many)+" deleted.")
	w.line("}")
}

// ModelFile is the Go source of models/<one>.go for a table with no model.
func (r *Resource) ModelFile() []byte {
	w := &writer{}
	imports := map[string]bool{}
	type line struct{ name, typ, tag string }
	var fields []line
	var relations []line
	for _, c := range r.Columns {
		t := modelType(c)
		if t == "" {
			continue
		}
		if strings.Contains(t, "time.Time") {
			imports["time"] = true
		}
		if strings.Contains(t, "db.JSON") {
			imports["go.laravel.com/db"] = true
		}
		name := Pascal(c.Name)
		tag := fmt.Sprintf("json:%q", c.Name)
		var opts []string
		if ColumnOf(name) != c.Name {
			opts = append(opts, c.Name)
		} else if c.HasDefault && !c.Primary {
			opts = append(opts, "")
		}
		if c.HasDefault && !c.Primary {
			opts = append(opts, "default")
		}
		if len(opts) > 0 {
			tag += fmt.Sprintf(" db:%q", strings.Join(opts, ","))
		}
		fields = append(fields, line{name, t, tag})
		if c.Foreign != nil && c.Foreign.Model != "" && strings.HasSuffix(c.Name, "_id") {
			rel := strings.TrimSuffix(c.Name, "_id")
			relations = append(relations, line{Pascal(rel), "*" + c.Foreign.Model,
				fmt.Sprintf(`json:"%s,omitzero" model:"belongs_to,foreign_key=%s"`, rel, c.Name)})
		}
	}
	w.line("package models")
	w.line("")
	if len(imports) > 0 {
		w.line("import (")
		for _, path := range []string{"time", "go.laravel.com/db"} {
			if imports[path] {
				w.line("%q", path)
			}
		}
		w.line(")")
		w.line("")
	}
	w.line("// %s is a row of the %s table.", r.Model, r.Table)
	w.line("type %s struct {", r.Model)
	for _, f := range fields {
		w.line("%s %s `%s`", f.name, f.typ, f.tag)
	}
	if len(relations) > 0 {
		w.line("")
		for _, f := range relations {
			w.line("%s %s `%s`", f.name, f.typ, f.tag)
		}
	}
	w.line("}")
	if TableOf(r.Model) != r.Table {
		w.line("")
		w.line("func (%s) TableName() string { return %q }", r.Model, r.Table)
	}

	return w.bytes()
}

// modelType is the model field's Go type for a column, "" to leave it out.
func modelType(c Column) string {
	var t string
	switch c.Kind {
	case KindString, KindText, KindTime:
		t = "string"
	case KindInteger:
		t = "int64"
	case KindDecimal:
		t = "float64"
	case KindBoolean:
		t = "bool"
	case KindDate, KindDatetime:
		t = "time.Time"
	case KindJSON:
		t = "db.JSON[map[string]any]"
	default:
		return ""
	}
	if c.Nullable && !c.Primary {
		return "*" + t
	}

	return t
}

type writer struct{ b strings.Builder }

func (w *writer) line(format string, args ...any) {
	if len(args) == 0 {
		w.b.WriteString(format)
	} else {
		fmt.Fprintf(&w.b, format, args...)
	}
	w.b.WriteByte('\n')
}

func (w *writer) bytes() []byte { return []byte(w.b.String()) }
