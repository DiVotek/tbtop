package admin

import (
	"context"
	"reflect"
	"testing"
)

// A date's MinDate/MaxDate and a daterange's order were enforced by the picker
// alone; a crafted request saved any value (RuleWalkerTemporalBoundsTest.php).
func temporalErrors(t *testing.T, field Field, input map[string]any) ValidationErrors {
	t.Helper()
	ctx := NewCtx(context.Background())
	_, errs, err := Validate(ctx, input, CollectRules(ctx, []any{field}), ValidateOptions{})
	if err != nil {
		t.Fatal(err)
	}

	return errs
}

func TestABoundedDateGetsAfterAndBeforeOrEqual(t *testing.T) {
	s := &S{}
	rules := CollectRules(NewCtx(context.Background()), []any{s.Date("day").MinDate("2026-01-01").MaxDate("2026-12-31")})
	want := map[string][]string{"day": {"nullable", "after_or_equal:2026-01-01", "before_or_equal:2026-12-31"}}
	if !reflect.DeepEqual(rules, want) {
		t.Fatalf("rules = %v, want %v", rules, want)
	}
	bounded := func() Field { return s.Date("day").MinDate("2026-01-01").MaxDate("2026-12-31") }
	if got := temporalErrors(t, bounded(), map[string]any{"day": "2025-12-31"})["day"]; len(got) != 1 || got[0] != "The day field must be a date after or equal to 2026-01-01." {
		t.Fatalf("before minDate: %v", got)
	}
	if got := temporalErrors(t, bounded(), map[string]any{"day": "2027-01-01"}); len(got["day"]) != 1 {
		t.Fatalf("after maxDate: %v", got)
	}
	for _, ok := range []any{"2026-06-01", nil} {
		if got := temporalErrors(t, bounded(), map[string]any{"day": ok}); len(got) != 0 {
			t.Fatalf("%v: %v", ok, got)
		}
	}
}

func TestADaterangeWhoseEndPrecedesItsStartFails(t *testing.T) {
	s := &S{}
	got := temporalErrors(t, s.Daterange("period"), map[string]any{"period": map[string]any{"from": "2026-12-05", "to": "2026-12-01"}})
	if len(got["period"]) != 1 || got["period"][0] != "The period field must be a date after or equal to 2026-12-05." {
		t.Fatalf("out of order: %v", got)
	}
	for _, ok := range []any{map[string]any{"from": "2026-12-01", "to": "2026-12-05"}, map[string]any{"from": "2026-12-01", "to": nil}, nil} {
		if got := temporalErrors(t, s.Daterange("period"), map[string]any{"period": ok}); len(got) != 0 {
			t.Fatalf("%v: %v", ok, got)
		}
	}
}
