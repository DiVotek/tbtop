package admin

import (
	"strings"
	"testing"
)

func TestColumnVisibleFromShipsTheBreakpoint(t *testing.T) {
	wire, err := Col("views").VisibleFrom("md").Wire(nil)
	if err != nil {
		t.Fatal(err)
	}
	if got := wire.(map[string]any)["visibleFrom"]; got != "md" {
		t.Fatalf("visibleFrom = %v, want md", got)
	}
	plain, _ := Col("views").Wire(nil)
	if _, ok := plain.(map[string]any)["visibleFrom"]; ok {
		t.Fatal("visibleFrom set without a call")
	}
}

func TestColumnVisibleFromRejectsAnUnknownBreakpoint(t *testing.T) {
	msg := mustPanic(t, func() { Col("views").VisibleFrom("2xl") })
	if !strings.Contains(msg, "visibleFrom") {
		t.Fatalf("panic = %q", msg)
	}
}
