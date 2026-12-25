package scaffold

import (
	"go/ast"
	"go/parser"
	"go/token"
	"os"
	"path/filepath"
	"reflect"
	"strconv"
	"strings"
)

// Model is a struct of the app's models package, read from its source.
type Model struct {
	Name, Table, File string
	Fields            []ModelField
}

// ModelField is one exported field of a model.
type ModelField struct {
	Name, Column, Type string
	Pointer, Default   bool
	// BelongsTo is the foreign key column of a belongs_to relationship
	// field, and JSON its name in JSON ("author").
	BelongsTo, JSON string
}

// Models reads the struct types declared in dir (the app's models/), keyed
// by table: a TableName method returning a string literal, or the type's
// name made plural. A struct without an ID field is not a model.
func Models(dir string) (map[string]*Model, error) {
	entries, err := os.ReadDir(dir)
	if err != nil {
		if os.IsNotExist(err) {
			return map[string]*Model{}, nil
		}

		return nil, err
	}
	byName := map[string]*Model{}
	tables := map[string]string{}
	for _, e := range entries {
		if e.IsDir() || !strings.HasSuffix(e.Name(), ".go") || strings.HasSuffix(e.Name(), "_test.go") {
			continue
		}
		path := filepath.Join(dir, e.Name())
		file, err := parser.ParseFile(token.NewFileSet(), path, nil, 0)
		if err != nil {
			return nil, err
		}
		for _, decl := range file.Decls {
			switch d := decl.(type) {
			case *ast.GenDecl:
				for _, spec := range d.Specs {
					t, ok := spec.(*ast.TypeSpec)
					if !ok || t.TypeParams != nil {
						continue
					}
					if st, ok := t.Type.(*ast.StructType); ok {
						if m := model(t.Name.Name, st); m != nil {
							m.File = path
							byName[m.Name] = m
						}
					}
				}
			case *ast.FuncDecl:
				if name, table, ok := tableMethod(d); ok {
					tables[name] = table
				}
			}
		}
	}
	out := map[string]*Model{}
	for name, m := range byName {
		m.Table = TableOf(name)
		if table, ok := tables[name]; ok {
			m.Table = table
		}
		out[m.Table] = m
	}

	return out, nil
}

// ModelNamed is the model called name, or nil.
func ModelNamed(models map[string]*Model, name string) *Model {
	for _, m := range models {
		if m.Name == name {
			return m
		}
	}

	return nil
}

func model(name string, st *ast.StructType) *Model {
	m := &Model{Name: name}
	hasID := false
	for _, f := range st.Fields.List {
		if len(f.Names) == 0 {
			continue // embedded: model.Model or a shared timestamps struct
		}
		tag := reflect.StructTag("")
		if f.Tag != nil {
			raw, _ := strconv.Unquote(f.Tag.Value)
			tag = reflect.StructTag(raw)
		}
		for _, ident := range f.Names {
			if !ident.IsExported() {
				continue
			}
			field, ok := modelField(ident.Name, f.Type, tag)
			if !ok {
				continue
			}
			if ident.Name == "ID" && field.Column != "" {
				hasID = true
			}
			m.Fields = append(m.Fields, field)
		}
	}
	if !hasID {
		return nil
	}

	return m
}

// modelField reads one exported struct field: a belongs_to relation, or a
// column (Column set). ok is false for other relations and db:"-" fields.
func modelField(name string, typ ast.Expr, tag reflect.StructTag) (ModelField, bool) {
	field := ModelField{Name: name, Type: types(typ)}
	_, field.Pointer = typ.(*ast.StarExpr)
	jsonName, _, _ := strings.Cut(tag.Get("json"), ",")
	field.JSON = jsonName
	if rel := tag.Get("model"); strings.HasPrefix(rel, "belongs_to") {
		field.BelongsTo = ColumnOf(name) + "_id"
		for _, opt := range strings.Split(rel, ",") {
			if fk, ok := strings.CutPrefix(opt, "foreign_key="); ok {
				field.BelongsTo = fk
			}
		}

		return field, true
	}
	if tag.Get("model") != "" {
		return field, false // has_many and the other relationships
	}
	column, opts, _ := strings.Cut(tag.Get("db"), ",")
	if column == "-" {
		return field, false
	}
	if column == "" {
		column = ColumnOf(name)
	}
	field.Column = column
	field.Default = strings.Contains(","+opts+",", ",default,")

	return field, true
}

// Columns are the model's columns as a table would hold them, for a model
// whose table is not in the database yet.
func (m *Model) Columns() []Column {
	var out []Column
	for _, f := range m.Fields {
		if f.Column == "" {
			continue
		}
		c := Column{Name: f.Column, Kind: goKind(f.Type), Nullable: f.Pointer, HasDefault: f.Default}
		if f.Name == "ID" {
			c.Primary, c.AutoIncrement = true, strings.Contains(f.Type, "int")
		}
		out = append(out, c)
	}

	return out
}

// Relation is the JSON name of the belongs_to field for the key column, "".
func (m *Model) Relation(column string) string {
	if m == nil {
		return ""
	}
	for _, f := range m.Fields {
		if f.BelongsTo == column && f.JSON != "" && f.JSON != "-" {
			return f.JSON
		}
	}

	return ""
}

func goKind(t string) Kind {
	t = strings.TrimPrefix(t, "*")
	switch {
	case t == "bool":
		return KindBoolean
	case strings.HasPrefix(t, "int") || strings.HasPrefix(t, "uint"):
		return KindInteger
	case strings.HasPrefix(t, "float") || t == "numeric.Decimal":
		return KindDecimal
	case t == "string":
		return KindString
	case t == "time.Time":
		return KindDatetime
	case t == "date.Date":
		return KindDate
	case strings.HasPrefix(t, "db.JSON"):
		return KindJSON
	default:
		return KindOther
	}
}

func types(e ast.Expr) string {
	switch t := e.(type) {
	case *ast.Ident:
		return t.Name
	case *ast.StarExpr:
		return "*" + types(t.X)
	case *ast.SelectorExpr:
		return types(t.X) + "." + t.Sel.Name
	case *ast.ArrayType:
		return "[]" + types(t.Elt)
	case *ast.MapType:
		return "map[" + types(t.Key) + "]" + types(t.Value)
	case *ast.IndexExpr:
		return types(t.X) + "[" + types(t.Index) + "]"
	case *ast.IndexListExpr:
		parts := make([]string, len(t.Indices))
		for i, index := range t.Indices {
			parts[i] = types(index)
		}

		return types(t.X) + "[" + strings.Join(parts, ", ") + "]"
	default:
		return "?"
	}
}

// tableMethod reads `func (T) TableName() string { return "x" }`.
func tableMethod(d *ast.FuncDecl) (string, string, bool) {
	if d.Recv == nil || len(d.Recv.List) != 1 || d.Name.Name != "TableName" || d.Body == nil || len(d.Body.List) != 1 {
		return "", "", false
	}
	recv := types(d.Recv.List[0].Type)
	ret, ok := d.Body.List[0].(*ast.ReturnStmt)
	if !ok || len(ret.Results) != 1 {
		return "", "", false
	}
	lit, ok := ret.Results[0].(*ast.BasicLit)
	if !ok || lit.Kind != token.STRING {
		return "", "", false
	}
	table, err := strconv.Unquote(lit.Value)

	return strings.TrimPrefix(recv, "*"), table, err == nil
}
