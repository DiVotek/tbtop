package admin

import "testing"

func TestMediaCollapsibleAndCollapsedShipAsOptions(t *testing.T) {
	s := &S{}
	f := s.Media("gallery").Multiple().Collapsible()
	if f.opts["collapsible"] != true {
		t.Fatalf("collapsible = %v, want true", f.opts["collapsible"])
	}
	if _, ok := f.opts["collapsed"]; ok {
		t.Fatal("collapsed set without a call")
	}
	if g := s.Media("gallery").Multiple().Collapsed(); g.opts["collapsed"] != true {
		t.Fatalf("collapsed = %v, want true", g.opts["collapsed"])
	}
}
