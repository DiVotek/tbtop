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
	if style := r.URL.Query().Get("style"); slices.Contains(admin.StylePresets(), style) {
		session.Put(sessionStyle, style)
	}
	if layout := r.URL.Query().Get("nav"); slices.Contains(admin.Navigations(), layout) {
		session.Put(sessionNavigation, layout)
	}
	if style, ok := session.Get(sessionStyle).(string); ok && slices.Contains(admin.StylePresets(), style) {
		r = admin.WithAppearance(r, m.panel, func(a *admin.Appearance) { a.StylePreset = style })
	}
	if layout, ok := session.Get(sessionNavigation).(string); ok && slices.Contains(admin.Navigations(), layout) {
		r = admin.WithNavigation(r, layout)
	}

	return next(r)
}

// switchers are the header dropdowns that visit the page with ?nav= or ?style=.
func switchers(s *admin.S) []admin.Node {
	menu := func(label, param string, values []string) admin.Node {
		actions := make([]*admin.ActionBuilder, len(values))
		for i, value := range values {
			actions[i] = s.Action(param + "-" + value).Label(value).URL("?" + param + "=" + value)
		}

		return s.Dropdown(label, actions...)
	}

	return []admin.Node{menu("Layout", "nav", admin.Navigations()), menu("Style", "style", admin.StylePresets())}
}
