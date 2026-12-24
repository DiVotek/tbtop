package admin

import (
	"testing"

	"go.laravel.com/config"
)

// The panel raises a low input-field limit and keeps a higher or disabled one.
func TestPanelLimitsKeepAHigherHostLimit(t *testing.T) {
	for configured, want := range map[int]int{1000: panelInputFields, 0: panelInputFields, 80_000: 0, -1: 0} {
		cfg := &config.Config{Server: config.Server{MaxInputVars: configured}}
		if got := panelLimits(cfg); got.Fields != want || got.Body != 0 {
			t.Errorf("SERVER_MAX_INPUT_VARS=%d: limits %+v, want Fields %d", configured, got, want)
		}
	}
}
