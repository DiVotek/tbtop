package mcp

import (
	"fmt"
	"reflect"
	"slices"
	"sort"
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

// checkSchema refuses args with a key schema's properties lack, or without
// one it requires, as a typed operation's arguments are.
func checkSchema(path string, schema, args map[string]any) error {
	props, ok := schema["properties"].(map[string]any)
	if !ok {
		return nil
	}
	keys := make([]string, 0, len(props))
	for key := range props {
		keys = append(keys, key)
	}
	sort.Strings(keys)
	if extra, _ := schema["additionalProperties"].(bool); !extra {
		for key := range args {
			if _, ok := props[key]; !ok {
				return argsRefusal{fmt.Sprintf("%s takes no key %q; it takes: %s.", path, key, strings.Join(keys, ", "))}
			}
		}
	}
	var missing []string
	for _, key := range requiredKeys(schema["required"]) {
		if value, ok := args[key]; !ok || value == nil {
			missing = append(missing, key)
		}
	}
	if len(missing) > 0 {
		slices.Sort(missing)

		return argsRefusal{fmt.Sprintf("%s needs %s.", path, strings.Join(missing, ", "))}
	}

	return nil
}

func requiredKeys(v any) []string {
	switch list := v.(type) {
	case []string:
		return list
	case []any:
		out := []string{}
		for _, key := range list {
			if s, ok := key.(string); ok {
				out = append(out, s)
			}
		}

		return out
	}

	return nil
}
