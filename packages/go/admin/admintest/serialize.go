package admintest

import (
	"sort"

	"github.com/DiVotek/tbtop/packages/go/admin"
)

// posted is the form's values as the client posts them: the page hands a stored
// upload over as {path, url}, and the client sends back only its path. Values a
// test filled in are left as they are.
func (v *visit) posted(form string, data Bag) Bag {
	if form == "" || !v.rendered() {
		return data
	}
	found := named(v.trees(), "form", form)
	if len(found) == 0 {
		return data
	}
	out := clone(data)
	postScope(out, childNodes(found[0].options()))

	return out
}

// postScope rewrites the values of one scope: the form, or one repeater row.
func postScope(scope Bag, children []entry) {
	for _, child := range children {
		name := child.name()
		if child.kind() == "form" {
			continue // a form of its own, such as a modal's
		}
		if name == "" || !admin.IsFieldKind(child.kind()) {
			postScope(scope, childNodes(child.options()))

			continue
		}
		value, ok := scope[name]
		if !ok {
			continue
		}
		if child.kind() == "upload" {
			scope[name] = uploadPaths(value, child.options()["translatable"] == true)

			continue
		}
		nested := childNodes(child.options())
		switch rows := value.(type) {
		case []any:
			for _, row := range rows {
				if m, isMap := row.(map[string]any); isMap {
					postScope(m, nested)
				}
			}
		case map[string]any:
			postScope(rows, nested)
		}
	}
}

func uploadPaths(value any, translatable bool) any {
	switch v := value.(type) {
	case []any:
		out := make([]any, len(v))
		for i, item := range v {
			out[i] = uploadPaths(item, false)
		}

		return out
	case map[string]any:
		if path, ok := v["path"].(string); ok {
			return path
		}
		if translatable {
			out := map[string]any{}
			for locale, item := range v {
				out[locale] = uploadPaths(item, false)
			}

			return out
		}
	}

	return value
}

// childNodes are the nodes right under a node's options, through any list or
// map that holds them (children, schema, tabs and their bodies).
func childNodes(options any) []entry {
	out := []entry{}
	switch v := options.(type) {
	case map[string]any:
		if isNode(v) {
			return []entry{{node: v}}
		}
		keys := make([]string, 0, len(v))
		for k := range v {
			keys = append(keys, k)
		}
		sort.Strings(keys)
		for _, k := range keys {
			out = append(out, childNodes(v[k])...)
		}
	case []any:
		for _, item := range v {
			out = append(out, childNodes(item)...)
		}
	}

	return out
}
