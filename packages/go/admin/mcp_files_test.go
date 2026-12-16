package admin

import (
	"strings"
	"testing"
)

func TestRichtextDocumentsAreCheckedBeforeStoring(t *testing.T) {
	ok := map[string]any{"root": map[string]any{"type": "root", "children": []any{
		map[string]any{"type": "paragraph", "children": []any{
			map[string]any{"type": "text", "text": "Hi", "format": 0, "detail": 0, "mode": "normal", "style": ""},
		}, "format": "", "indent": 0, "direction": nil},
	}, "format": "", "indent": 0, "direction": nil}}
	if err := assertRichtextDocument("body", ok); err != nil {
		t.Fatalf("valid document refused: %v", err)
	}
	picture := map[string]any{"root": map[string]any{"type": "root", "children": []any{
		map[string]any{"type": "image", "version": 1, "mediaId": 12, "src": "/media/cat.webp", "alt": ""},
	}, "format": "", "indent": 0, "direction": nil}}
	if err := assertRichtextDocument("body", picture); err != nil {
		t.Fatalf("a media library picture refused: %v", err)
	}
	el := func(kind string, children []any, extra map[string]any) map[string]any {
		node := map[string]any{"type": kind, "children": children, "format": "", "indent": 0, "direction": nil}
		for k, v := range extra {
			node[k] = v
		}
		return node
	}
	text := map[string]any{"type": "text", "text": "Hi", "format": 0, "detail": 0, "mode": "normal", "style": ""}
	cell := el("tablecell", []any{el("paragraph", []any{text}, nil)}, map[string]any{"headerState": 1})
	tableAndRule := map[string]any{"root": el("root", []any{
		el("paragraph", []any{text}, map[string]any{"format": "center"}),
		map[string]any{"type": "horizontalrule", "version": 1},
		el("table", []any{el("tablerow", []any{cell, cell}, nil)}, nil),
	}, nil)}
	if err := assertRichtextDocument("body", tableAndRule); err != nil {
		t.Fatalf("a table, a divider and an aligned paragraph refused: %v", err)
	}
	if err := assertRichtextDocument("body", nil); err != nil {
		t.Fatalf("an empty editor is fine: %v", err)
	}
	cases := map[string]any{
		"must be a Lexical editor state":  "plain text",
		`unknown richtext node "mention"`: map[string]any{"root": map[string]any{"type": "root", "children": []any{map[string]any{"type": "mention"}}, "format": "", "indent": 0, "direction": nil}},
		`node "tablecell" at root.children[0].children[0].children[0] needs headerState`: map[string]any{"root": map[string]any{"type": "root", "children": []any{
			map[string]any{"type": "table", "children": []any{map[string]any{"type": "tablerow", "children": []any{
				map[string]any{"type": "tablecell", "children": []any{}, "format": "", "indent": 0, "direction": nil},
			}, "format": "", "indent": 0, "direction": nil}}, "format": "", "indent": 0, "direction": nil},
		}, "format": "", "indent": 0, "direction": nil}},
		`node "image" at root.children[0] needs mediaId`:    map[string]any{"root": map[string]any{"type": "root", "children": []any{map[string]any{"type": "image", "version": 1, "src": "/x.png", "alt": ""}}, "format": "", "indent": 0, "direction": nil}},
		`node "paragraph" at root.children[0] needs format`: map[string]any{"root": map[string]any{"type": "root", "children": []any{map[string]any{"type": "paragraph", "children": []any{}}}, "format": "", "indent": 0, "direction": nil}},
	}
	for want, doc := range cases {
		err := assertRichtextDocument("body", doc)
		if err == nil || !strings.Contains(err.Error(), want) {
			t.Errorf("want %q, got %v", want, err)
		}
	}
}

func TestRemoteReferencesMustMatchTheFieldShape(t *testing.T) {
	ref := map[string]any{"url": "https://example.com/a.png"}
	for _, c := range []struct {
		value                  any
		multiple, translatable bool
		want                   bool
	}{
		{ref, false, false, true},
		{ref, true, false, false},
		{[]any{ref, "kept/path.png"}, true, false, true},
		{map[string]any{"en": ref}, false, true, true},
		{map[string]any{"en": ref}, false, false, false},
		{map[string]any{"url": "x", "size": "1"}, false, false, false},
	} {
		if got := placed(c.value, c.multiple, c.translatable); got != c.want {
			t.Errorf("placed(%v, multiple=%v, translatable=%v) = %v", c.value, c.multiple, c.translatable, got)
		}
	}
	if !isRemote(ref) || isRemote(map[string]any{"url": "x", "size": "1"}) {
		t.Error("isRemote takes only url and name")
	}
}

func TestAFileFieldMayKeepItsStoredEntriesBesideNewURLs(t *testing.T) {
	stored := []any{"a.png", "b.png"}
	ref := map[string]any{"url": "https://example.com/c.png"}
	if !unchangedFile([]any{"a.png", "b.png", ref}, stored, true) {
		t.Error("appending a {url} keeps the stored entries")
	}
	if unchangedFile([]any{"a.png"}, stored, true) {
		t.Error("dropping a stored entry is a change")
	}
	if unchangedFile("c.png", "a.png", true) {
		t.Error("swapping a path is a change")
	}
	if !unchangedFile(12, "12", false) {
		t.Error(`a stored 12 matches "12"`)
	}
}
