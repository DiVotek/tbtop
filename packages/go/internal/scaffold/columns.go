package scaffold

import (
	"regexp"
	"strconv"
	"strings"
	"unicode"

	"go.laravel.com/str"
)

// Kind is what a column holds, as far as a form and a table care.
type Kind string

const (
	KindString   Kind = "string"
	KindText     Kind = "text"
	KindInteger  Kind = "integer"
	KindDecimal  Kind = "decimal"
	KindBoolean  Kind = "boolean"
	KindDate     Kind = "date"
	KindDatetime Kind = "datetime"
	KindTime     Kind = "time"
	KindJSON     Kind = "json"
	// KindOther has no field or column of its own: binary, uuid keys,
	// vectors, network addresses.
	KindOther Kind = "other"
)

// Column is one column of the table a resource edits.
type Column struct {
	Name string
	Kind Kind
	// Length is a string column's declared length, 0 when none.
	Length        int
	Nullable      bool
	HasDefault    bool
	AutoIncrement bool
	Primary       bool
	Unique        bool
	Foreign       *Foreign
}

// Foreign is the table and column a foreign key points at.
type Foreign struct {
	Table, Column string
	// Model is the Go type in the app's models package for Table, "" when
	// there is none.
	Model string
	// Label is the column of Table a picker shows: name, title, email or
	// the key.
	Label string
	// Relation is the JSON name of the model's belongs_to field for this
	// key ("author" for author_id), "" when the model has none.
	Relation string
}

var lengthPattern = regexp.MustCompile(`\((\d+)\)`)

// integerTypes are the integer type names of SQLite, PostgreSQL and MySQL.
var integerTypes = map[string]bool{
	"int": true, "integer": true, "bigint": true, "smallint": true, "tinyint": true,
	"mediumint": true, "int2": true, "int4": true, "int8": true, "serial": true,
	"bigserial": true, "smallserial": true, "serial4": true, "serial8": true, "year": true,
}

// KindOf reads a column type as the database reports it (varchar(255),
// tinyint(1), timestamp without time zone, …).
func KindOf(sqlType string) (Kind, int) {
	t := strings.ToLower(strings.TrimSpace(sqlType))
	length := 0
	if m := lengthPattern.FindStringSubmatch(t); m != nil {
		length, _ = strconv.Atoi(m[1])
	}
	base := t
	if i := strings.IndexAny(base, "( "); i >= 0 {
		base = base[:i]
	}
	switch {
	case t == "tinyint(1)" || base == "bool" || base == "boolean" || base == "bit" && length <= 1:
		return KindBoolean, 0
	case base == "real" || base == "float" || base == "double" || base == "decimal" || base == "numeric" ||
		base == "money" || strings.HasPrefix(base, "float"):
		return KindDecimal, 0
	case base == "char" || base == "varchar" || base == "character" || base == "nvarchar" || base == "nchar" ||
		base == "citext" || base == "enum" || base == "set" || base == "string":
		return KindString, length
	case strings.HasSuffix(base, "text") || base == "clob":
		return KindText, 0
	case integerTypes[base]:
		return KindInteger, 0
	case base == "date":
		return KindDate, 0
	case strings.HasPrefix(base, "datetime") || strings.HasPrefix(base, "timestamp"):
		return KindDatetime, 0
	case base == "time":
		return KindTime, 0
	case base == "json" || base == "jsonb":
		return KindJSON, 0
	default:
		return KindOther, 0
	}
}

// Words splits a Go or snake name into lowercase words: BlogPost and
// blog_post are "blog post".
func Words(name string) []string {
	var words []string
	var current []rune
	runes := []rune(name)
	flush := func() {
		if len(current) > 0 {
			words = append(words, strings.ToLower(string(current)))
			current = nil
		}
	}
	for i, r := range runes {
		switch {
		case r == '_' || r == '-' || r == ' ' || r == '.':
			flush()
		case unicode.IsUpper(r) && len(current) > 0 &&
			(unicode.IsLower(runes[i-1]) || unicode.IsDigit(runes[i-1]) || i+1 < len(runes) && unicode.IsLower(runes[i+1])):
			flush()
			current = append(current, r)
		default:
			current = append(current, r)
		}
	}
	flush()

	return words
}

// initialisms are the words Go writes in capitals (golint's list, the part a
// column name can hold).
var initialisms = map[string]bool{
	"id": true, "url": true, "uri": true, "api": true, "ip": true, "html": true, "json": true, "uuid": true,
	"sql": true, "http": true, "https": true, "css": true, "ui": true, "xml": true, "sku": true,
}

// Pascal is the Go exported name for a snake name: author_id is AuthorID.
func Pascal(name string) string {
	var b strings.Builder
	for _, w := range Words(name) {
		if initialisms[w] {
			b.WriteString(strings.ToUpper(w))

			continue
		}
		b.WriteString(strings.ToUpper(w[:1]) + w[1:])
	}

	return b.String()
}

// Camel is Pascal with the first word lowercase: blog_post is blogPost.
func Camel(name string) string {
	words := Words(name)
	if len(words) == 0 {
		return ""
	}

	return words[0] + Pascal(strings.Join(words[1:], "_"))
}

// Snake joins the words with underscores: BlogPost is blog_post.
func Snake(name string) string { return strings.Join(Words(name), "_") }

// Kebab joins the words with dashes: BlogPost is blog-post.
func Kebab(name string) string { return strings.Join(Words(name), "-") }

// Headline is a label: author_id is "Author id", BlogPost "Blog post".
func Headline(name string) string {
	s := strings.Join(Words(name), " ")
	if s == "" {
		return s
	}

	return strings.ToUpper(s[:1]) + s[1:]
}

// TableOf is Laravel for Go's table for a model type (db.TableName): the
// plural of its snake name, BlogPost is blog_posts and Person people.
func TableOf(model string) string { return str.Plural(str.Snake(model)) }

// ColumnOf is the column Laravel for Go maps a model field to.
func ColumnOf(field string) string { return str.Snake(field) }
