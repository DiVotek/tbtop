package panel

import (
	"slices"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/web"
)

const (
	sessionStyle      = "demo.style"
	sessionNavigation = "demo.nav"
)

// shellSwitch is demo-only: ?style=<preset> and ?nav=<layout> pick the shadcn
// style preset and the navigation layout for the visitor's session. The panel
// is shared by every request, so the pick goes through admin.WithAppearance and
// admin.WithNavigation instead of the panel itself.
type shellSwitch struct{ panel *admin.Panel }

func (m shellSwitch) Handle(r *web.Request, next web.Next) *web.Response {
	if !r.HasSession() {
		return next(r)
	}
	session := r.Session()
	if style := admin.StylePreset(r.URL.Query().Get("style")); slices.Contains(admin.StylePresets(), style) {
		session.Put(sessionStyle, string(style))
	}
	if layout := admin.Navigation(r.URL.Query().Get("nav")); slices.Contains(admin.Navigations(), layout) {
		session.Put(sessionNavigation, string(layout))
	}
	if saved, ok := session.Get(sessionStyle).(string); ok && slices.Contains(admin.StylePresets(), admin.StylePreset(saved)) {
		r = admin.WithAppearance(r, m.panel, func(a *admin.Appearance) { a.StylePreset = admin.StylePreset(saved) })
	}
	if saved, ok := session.Get(sessionNavigation).(string); ok && slices.Contains(admin.Navigations(), admin.Navigation(saved)) {
		r = admin.WithNavigation(r, admin.Navigation(saved))
	}

	return next(r)
}

// switchers are the header dropdowns that visit the page with ?nav= or ?style=.
func switchers(s *admin.S) []admin.Node {
	return []admin.Node{
		menu(s, "Layout", "nav", admin.Navigations()),
		menu(s, "Style", "style", admin.StylePresets()),
	}
}

func menu[T ~string](s *admin.S, label, param string, values []T) admin.Node {
	actions := make([]*admin.ActionBuilder, len(values))
	for i, value := range values {
		actions[i] = s.Action(param + "-" + string(value)).Label(string(value)).URL("?" + param + "=" + string(value))
	}

	return s.Dropdown(label, actions...)
}
