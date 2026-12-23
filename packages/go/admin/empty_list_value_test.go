package admin

import "testing"

// The client submits null for a list it emptied (last file removed, dependent
// reset) and for a record whose JSON column is NULL; that must save unless a
// rule demands a value.
func TestAnEmptyListValuePassesUnlessRequired(t *testing.T) {
	s := NewS(nil)
	data := map[string]any{"tags": nil, "gallery": nil}
	if errs := validateFields(t, data, s.Select("tags").Multiple(), s.Upload("gallery").Multiple()); len(errs) > 0 {
		t.Fatalf("an optional list must accept no value: %v", errs)
	}
	errs := validateFields(t, data, s.Select("tags").Multiple().Required(), s.Upload("gallery").Multiple().Required())
	if len(errs["tags"]) == 0 || len(errs["gallery"]) == 0 {
		t.Fatalf("a required list must reject no value: %v", errs)
	}
}
