// Package scaffold writes and edits the Go source of a host app: the shared
// part of the install CLI (cmd/tbtop) and the admin's make:tbtop-resource
// command. Every edit is an insertion at an offset the parsed file gives, then
// gofmt, so the host's own formatting and comments stay as they are.
package scaffold

import (
	"bufio"
	"bytes"
	"errors"
	"fmt"
	"go/ast"
	"go/format"
	"go/parser"
	"go/printer"
	"go/token"
	"io/fs"
	"os"
	"path/filepath"
	"strconv"
	"strings"
)

// Module is the module path of the go.mod in dir.
func Module(dir string) (string, error) {
	file, err := os.Open(filepath.Join(dir, "go.mod"))
	if err != nil {
		return "", fmt.Errorf("no go.mod in %s: run this from the app's root", dir)
	}
	defer file.Close()
	lines := bufio.NewScanner(file)
	for lines.Scan() {
		if rest, ok := strings.CutPrefix(strings.TrimSpace(lines.Text()), "module "); ok {
			return strings.Trim(strings.TrimSpace(rest), `"`), nil
		}
	}

	return "", fmt.Errorf("%s/go.mod has no module line", dir)
}

// Outcome is what a write or an edit did to one file.
type Outcome int

const (
	// Written is a new file, or one --force replaced.
	Written Outcome = iota
	// Exists is a file left untouched because it was already there.
	Exists
	// Changed is an existing file an edit changed.
	Changed
	// Unchanged is an existing file that already had the edit.
	Unchanged
)

// Write writes src, gofmt'd, to path unless a file is there and force is false.
func Write(path string, src []byte, force bool) (Outcome, error) {
	formatted, err := format.Source(src)
	if err != nil {
		return 0, fmt.Errorf("%s: generated source does not parse: %w", path, err)
	}
	if _, err := os.Stat(path); err == nil && !force {
		return Exists, nil
	} else if err != nil && !errors.Is(err, fs.ErrNotExist) {
		return 0, err
	}
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return 0, err
	}

	return Written, os.WriteFile(path, formatted, 0o644)
}

// File is a Go source file being edited in place.
type File struct {
	Path string
	// Module is the app's module path: Import puts the app's own packages
	// in their own group.
	Module  string
	src     []byte
	changed bool
}

// Open reads the Go file at path for editing.
func Open(path string) (*File, error) {
	src, err := os.ReadFile(path)
	if err != nil {
		return nil, err
	}

	return &File{Path: path, src: src}, nil
}

// Source is the file as it stands after the edits so far.
func (f *File) Source() []byte { return f.src }

// Save writes the file back, gofmt'd, when an edit changed it.
func (f *File) Save() (Outcome, error) {
	if !f.changed {
		return Unchanged, nil
	}
	formatted, err := format.Source(f.src)
	if err != nil {
		return 0, fmt.Errorf("%s: edited source does not parse: %w", f.Path, err)
	}

	return Changed, os.WriteFile(f.Path, formatted, 0o644)
}

func (f *File) parse() (*token.FileSet, *ast.File, error) {
	fset := token.NewFileSet()
	file, err := parser.ParseFile(fset, f.Path, f.src, parser.ParseComments)
	if err != nil {
		return nil, nil, err
	}

	return fset, file, nil
}

func (f *File) insert(at int, text string) {
	f.src = append(f.src[:at:at], append([]byte(text), f.src[at:]...)...)
	f.changed = true
}

// Import adds an import of path (named name when name is not empty) unless
// the file imports it already. It joins the group of its kind: the standard
// library, the app's own packages (under File.Module), or the rest.
func (f *File) Import(path, name string) error {
	fset, file, err := f.parse()
	if err != nil {
		return err
	}
	for _, spec := range file.Imports {
		if existing, _ := strconv.Unquote(spec.Path.Value); existing == path {
			return nil
		}
	}
	line := strconv.Quote(path)
	if name != "" {
		line = name + " " + line
	}
	for _, decl := range file.Decls {
		gen, ok := decl.(*ast.GenDecl)
		if !ok || gen.Tok != token.IMPORT {
			continue
		}
		if !gen.Lparen.IsValid() {
			// A single import line: turn it into a block.
			start, end := fset.Position(gen.Pos()).Offset, fset.Position(gen.End()).Offset
			old := string(f.src[fset.Position(gen.Specs[0].Pos()).Offset:end])
			f.src = append(f.src[:start:start], append([]byte("import (\n\t"+old+"\n)"), f.src[end:]...)...)
			f.changed = true

			return f.Import(path, name)
		}
		var last ast.Spec
		for _, spec := range gen.Specs {
			p, _ := strconv.Unquote(spec.(*ast.ImportSpec).Path.Value)
			if f.importKind(p) == f.importKind(path) {
				last = spec
			}
		}
		if last != nil {
			f.insert(fset.Position(last.End()).Offset, "\n\t"+line)
		} else {
			f.insert(fset.Position(gen.Rparen).Offset, "\n\t"+line+"\n")
		}

		return nil
	}
	f.insert(fset.Position(file.Name.End()).Offset, "\n\nimport "+line+"\n")

	return nil
}

// importKind sorts an import path into its gofmt group: 0 the standard
// library, 1 another module, 2 the app's own packages.
func (f *File) importKind(path string) int {
	switch {
	case f.Module != "" && (path == f.Module || strings.HasPrefix(path, f.Module+"/")):
		return 2
	case strings.Contains(strings.SplitN(path, "/", 2)[0], "."):
		return 1
	default:
		return 0
	}
}

// ErrNotFound is returned when the literal or variable an edit targets is not
// in the file.
var ErrNotFound = errors.New("not found")

// AppendToField adds item to the list in field of the first composite literal
// of type typeName (as written in the file, such as laravel.Options or
// admin.Panel), creating the field as `field: listType{item}` when the literal
// lacks it. An item already in the list, spaces aside, is left alone.
func (f *File) AppendToField(typeName, field, listType, item string) error {
	fset, file, err := f.parse()
	if err != nil {
		return err
	}
	var target *ast.CompositeLit
	ast.Inspect(file, func(n ast.Node) bool {
		lit, ok := n.(*ast.CompositeLit)
		if target != nil || !ok || lit.Type == nil {
			return target == nil
		}
		if exprString(fset, lit.Type) == typeName {
			target = lit
		}

		return target == nil
	})
	if target == nil {
		return fmt.Errorf("%s: no %s{…} literal: %w", f.Path, typeName, ErrNotFound)
	}
	for _, elt := range target.Elts {
		kv, ok := elt.(*ast.KeyValueExpr)
		if !ok {
			continue
		}
		if key, ok := kv.Key.(*ast.Ident); ok && key.Name == field {
			list, ok := kv.Value.(*ast.CompositeLit)
			if !ok {
				return fmt.Errorf("%s: %s.%s is not a list literal: %w", f.Path, typeName, field, ErrNotFound)
			}
			f.appendElement(fset, list, item)

			return nil
		}
	}
	f.insert(fset.Position(target.Rbrace).Offset, closing(f.src, fset.Position(target.Rbrace).Offset)+field+": "+listType+"{"+item+"},\n")

	return nil
}

// AppendToVar adds item to the list literal assigned to the package-level
// variable name, such as `var All = []laravel.Command{…}`.
func (f *File) AppendToVar(name, item string) error {
	fset, file, err := f.parse()
	if err != nil {
		return err
	}
	for _, decl := range file.Decls {
		gen, ok := decl.(*ast.GenDecl)
		if !ok || gen.Tok != token.VAR {
			continue
		}
		for _, spec := range gen.Specs {
			value := spec.(*ast.ValueSpec)
			for i, ident := range value.Names {
				if ident.Name != name || i >= len(value.Values) {
					continue
				}
				list, ok := value.Values[i].(*ast.CompositeLit)
				if !ok {
					return fmt.Errorf("%s: %s is not a list literal: %w", f.Path, name, ErrNotFound)
				}
				f.appendElement(fset, list, item)

				return nil
			}
		}
	}

	return fmt.Errorf("%s: no var %s: %w", f.Path, name, ErrNotFound)
}

// Contains reports whether the file's source holds text, spaces aside.
func (f *File) Contains(text string) bool {
	return strings.Contains(squash(string(f.src)), squash(text))
}

func (f *File) appendElement(fset *token.FileSet, list *ast.CompositeLit, item string) {
	for _, elt := range list.Elts {
		if squash(exprString(fset, elt)) == squash(item) {
			return
		}
	}
	at := fset.Position(list.Rbrace).Offset
	if len(list.Elts) == 0 {
		f.insert(at, item)

		return
	}
	last := fset.Position(list.Elts[len(list.Elts)-1].End()).Offset
	multiline := bytes.ContainsRune(f.src[fset.Position(list.Lbrace).Offset:at], '\n')
	if !multiline {
		f.insert(last, ", "+item)

		return
	}
	// Multi-line: Go requires the last element's trailing comma, so the
	// item goes on a line of its own, just before the closing brace's line
	// (after any comment that ends the last element's line).
	lineStart := bytes.LastIndexByte(f.src[:at], '\n') + 1
	f.insert(lineStart, item+",\n")
}

// closing is what goes before a new key at offset (the literal's closing
// brace): a newline when the brace shares its line with the last element.
func closing(src []byte, offset int) string {
	before := bytes.TrimRight(src[:offset], " \t")
	if len(before) > 0 && before[len(before)-1] == '\n' {
		return ""
	}
	if len(before) > 0 && before[len(before)-1] != ',' && before[len(before)-1] != '{' {
		return ",\n"
	}

	return "\n"
}

func exprString(fset *token.FileSet, node ast.Node) string {
	var buf bytes.Buffer
	_ = printer.Fprint(&buf, fset, node)

	return buf.String()
}

func squash(s string) string { return strings.Join(strings.Fields(s), "") }
