package mcp

import (
	"fmt"
	"reflect"
	"strings"
)

// listArgs is a list input's List (List's method, promoted to the types
// that embed it).
func (l List) listArgs() List { return l }

// pageItem is the item type of a Page answer.
func (Page[T]) pageItem() reflect.Type { return reflect.TypeFor[T]() }

// checkFields refuses a fields entry the items do not have, with the keys
// they do: a misspelled key would otherwise drop out of every item unseen.
func checkFields(path string, in, out any) error {
	args, ok := in.(interface{ listArgs() List })
	page, isPage := out.(interface{ pageItem() reflect.Type })
	if !ok || !isPage {
		return nil
	}
	for _, field := range args.listArgs().Fields {
		if missing, keys := missingKey(page.pageItem(), strings.Split(field, ".")); missing != "" {
			return argsRefusal{fmt.Sprintf("%s: fields: an item has no %s; it has: %s.", path, missing, strings.Join(keys, ", "))}
		}
	}

	return nil
}

// missingKey is the first segment of a dotted key t does not have, and the
// keys at that level; "" when t has it, or cannot tell (a map, any, a type
// that writes itself).
func missingKey(t reflect.Type, segments []string) (string, []string) {
	for t.Kind() == reflect.Pointer || t.Kind() == reflect.Slice || t.Kind() == reflect.Array {
		t = t.Elem()
	}
	if len(segments) == 0 || t.Kind() != reflect.Struct || t.Implements(marshaler) || reflect.PointerTo(t).Implements(marshaler) {
		return "", nil
	}
	for _, f := range structFields(t) {
		if f.name == segments[0] {
			return missingKey(f.typ, segments[1:])
		}
	}

	return segments[0], jsonKeys(t)
}
