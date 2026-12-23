package admin_test

import (
	"reflect"
	"testing"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/admintest"
)

// defaultsPanel shows the labels the DSL writes itself: the view modal, the
// form footer, the Any/Yes/No options and the copy toast.
func defaultsPanel() *admin.Panel {
	panel := langPanel()
	panel.Pages = []*admin.Page{{
		Path: "defaults/{lang}", Title: "Defaults",
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Stack(
				s.Form("post",
					s.Radio("published").Ternary(),
					s.DisplayValue("A-1").Copyable(),
					s.SaveCancel("/admin"),
				).OnSubmit(func(*admin.ActionCtx, map[string]any) (admin.Outcome, error) { return nil, nil }),
				s.ActionsRow(s.ViewAction(admin.ViewOpts{
					Load: func(*admin.ActionCtx) (map[string]any, error) { return map[string]any{}, nil },
					Body: s.DisplayValue(nil).Field("title"),
				})),
			), nil
		},
	}}

	return panel
}

// The DSL's own labels read from the panel's catalog in the UI locale, when
// the host's lang files don't translate them.
func TestDSLDefaultTextsFollowTheUILocale(t *testing.T) {
	client := installWithLang(t, defaultsPanel())
	for _, tc := range []struct {
		lang string
		want []any
	}{
		{"uk", []any{"Будь-яке", "Так", "Ні", "Скопійовано", "Зберегти", "Скасувати", "Переглянути", "Перегляд запису", "Закрити"}},
		{"en", []any{"Any", "Yes", "No", "Copied", "Save", "Cancel", "View", "View record", "Close"}},
	} {
		tree := admintest.New(t, client.Client, "/admin").Page("defaults/{lang}", admintest.Params{"lang": tc.lang}).AssertOK().Response().JSON
		var got []any
		radio, _ := options(node(tree, "radio", "published"))["options"].([]any)
		for _, option := range radio {
			got = append(got, option.(map[string]any)["label"])
		}
		copyable, _ := options(node(tree, "displayValue", ""))["copyable"].(map[string]any)
		view := options(node(tree, "action", "view"))
		spec, _ := view["spec"].(map[string]any)
		got = append(got,
			copyable["message"],
			options(node(tree, "action", "save"))["label"],
			options(node(tree, "action", "cancel"))["label"],
			view["label"], spec["title"],
			options(node(tree, "action", "viewClose"))["label"],
		)
		if !reflect.DeepEqual(got, tc.want) {
			t.Fatalf("%s: %v, want %v", tc.lang, got, tc.want)
		}
	}
}
