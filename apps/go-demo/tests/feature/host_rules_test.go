package feature_test

import (
	"testing"

	"github.com/DiVotek/tbtop/packages/go/admin"
)

// Two rows sharing one value must not stand in for a value no row has.
func TestExistsChecksEveryDistinctValue(t *testing.T) {
	client := signedOut(t)
	ctx := admin.NewCtx(client.Context())
	exists := admin.DatabaseHostRules()["exists"].Check

	for value, want := range map[string]bool{"admin": true, "nope": false} {
		ok, _, err := exists(ctx, []any{"user", value}, []string{"users", "role"}, "role")
		if err != nil || ok != want {
			t.Errorf("exists(role in [user %s]) = %v (%v), want %v", value, ok, err, want)
		}
	}
}
