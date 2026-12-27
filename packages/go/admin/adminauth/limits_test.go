package adminauth

import "testing"

// auth.Validate caps sign-ins at five a minute on its own (go.laravel.com
// v0.6), so a higher MaxLoginAttempts would let the framework's message answer
// first; the panel's limit only ever lowers it.
func TestMaxLoginAttemptsStaysWithinTheFrameworksCap(t *testing.T) {
	for set, want := range map[int]int{0: 5, -1: 5, 3: 3, 5: 5, 10: 5} {
		a := &Auth[limitsUser]{MaxLoginAttempts: set}
		if got := a.maxLogins(); got != want {
			t.Errorf("MaxLoginAttempts %d gave %d, want %d", set, got, want)
		}
	}
}

type limitsUser struct{}

func (limitsUser) AuthIdentifier() string    { return "" }
func (limitsUser) AuthPassword() string      { return "" }
func (limitsUser) AuthRememberToken() string { return "" }
func (limitsUser) HasVerifiedEmail() bool    { return true }
