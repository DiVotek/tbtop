package admin

import (
	"encoding/json"
	"reflect"
	"testing"
)

type titles map[string]string

type jsonColumn[T any] struct{ V T }

func (j jsonColumn[T]) MarshalJSON() ([]byte, error) { return json.Marshal(j.V) }

func TestTranslatableRecordsOpenFromAnyStringKeyedMap(t *testing.T) {
	ctx := NewCtx(nil)
	ctx.ContentLocales = []string{"en", "uk"}
	s := NewS(ctx)
	children := []any{s.Text("title").Translatable()}
	want := map[string]any{"en": "Hello", "uk": "Привіт"}
	var missing *jsonColumn[titles]
	for name, value := range map[string]any{
		"map[string]any":    map[string]any{"en": "Hello", "uk": "Привіт"},
		"map[string]string": map[string]string{"en": "Hello", "uk": "Привіт"},
		"named map":         titles{"en": "Hello", "uk": "Привіт"},
		"JSON wrapper":      jsonColumn[titles]{V: titles{"en": "Hello", "uk": "Привіт"}},
		"JSON pointer":      &jsonColumn[titles]{V: titles{"en": "Hello", "uk": "Привіт"}},
	} {
		got := normalizeTranslatable(ctx, map[string]any{"title": value}, children)["title"]
		if !reflect.DeepEqual(got, want) {
			t.Errorf("%s: got %#v", name, got)
		}
	}
	scalar := normalizeTranslatable(ctx, map[string]any{"title": "Legacy"}, children)["title"]
	if !reflect.DeepEqual(scalar, map[string]any{"en": "Legacy", "uk": nil}) {
		t.Errorf("a legacy scalar lands in the default locale, got %#v", scalar)
	}
	if got := normalizeTranslatable(ctx, map[string]any{"title": missing}, children)["title"]; got != missing {
		t.Errorf("a typed nil stays empty, got %#v", got)
	}
}

func TestAnUnknownLocaleIsRejected(t *testing.T) {
	ctx := NewCtx(nil)
	ctx.ContentLocales = []string{"en", "uk"}
	s := NewS(ctx)
	rules := CollectRules(ctx, []any{s.Text("title").Translatable()})
	_, errs, err := Validate(ctx, map[string]any{"title": map[string]any{"en": "Hi", "xx": "spam"}}, rules, ValidateOptions{})
	if err != nil {
		t.Fatal(err)
	}
	if len(errs["title"]) == 0 {
		t.Fatalf("title.xx passed validation: %v", errs)
	}
	_, errs, _ = Validate(ctx, map[string]any{"title": map[string]any{"en": "Hi", "uk": "Привіт"}}, rules, ValidateOptions{})
	if len(errs) != 0 {
		t.Fatalf("known locales refused: %v", errs)
	}
}
