package admin_test

import (
	"context"
	"encoding/json"
	"testing"

	"github.com/DiVotek/tbtop/packages/go/admin"
)

func autosaveOf(t *testing.T, f *admin.FormBuilder) any {
	t.Helper()
	wired, err := f.Wire(admin.NewCtx(context.Background()))
	if err != nil {
		t.Fatal(err)
	}
	raw, err := json.Marshal(wired)
	if err != nil {
		t.Fatal(err)
	}
	var node struct {
		Options map[string]any `json:"options"`
	}
	if err := json.Unmarshal(raw, &node); err != nil {
		t.Fatal(err)
	}

	return node.Options["autosave"]
}

func TestFormAutosaveWire(t *testing.T) {
	s := admin.NewS(admin.NewCtx(context.Background()))
	got := autosaveOf(t, s.Form("a").Autosave("saveDraft"))
	want := map[string]any{"action": "saveDraft", "idle": float64(10), "max": float64(60)}
	if !equalJSON(got, want) {
		t.Fatalf("default timing: got %v", got)
	}
	got = autosaveOf(t, s.Form("b").AutosaveTiming(5, 30).Autosave("saveDraft"))
	want = map[string]any{"action": "saveDraft", "idle": float64(5), "max": float64(30)}
	if !equalJSON(got, want) {
		t.Fatalf("custom timing: got %v", got)
	}
	for name, f := range map[string]*admin.FormBuilder{
		"unset": s.Form("c"),
		"empty": s.Form("d").Autosave("").AutosaveTiming(5, 30),
		"off":   s.Form("e").Autosave("saveDraft").Autosave(""),
	} {
		if got := autosaveOf(t, f); got != nil {
			t.Fatalf("%s: autosave should be off, got %v", name, got)
		}
	}
}

func TestFormAutosaveTimingPanics(t *testing.T) {
	for name, timing := range map[string][2]int{"zero idle": {0, 60}, "max below idle": {30, 10}} {
		t.Run(name, func(t *testing.T) {
			defer func() {
				if recover() == nil {
					t.Fatal("expected a panic")
				}
			}()
			admin.NewS(admin.NewCtx(context.Background())).Form("a").AutosaveTiming(timing[0], timing[1])
		})
	}
}

func equalJSON(a, b any) bool {
	x, _ := json.Marshal(a)
	y, _ := json.Marshal(b)

	return string(x) == string(y)
}
