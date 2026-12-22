package mcp_test

import (
	"context"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/mcp"
	"go.laravel.com/web"
)

type exampleUserKey struct{}

// An API belongs to no panel, so it does not run a panel's Gates: a host
// whose operations are a panel's repeats the panel's checks for the call's
// user in the API's middleware, with Panel.Admits.
func ExampleNewAPI() {
	panel := &admin.Panel{ID: "admin", Prefix: "/admin", Gates: []admin.PanelGate{
		func(_ *web.Request, user any) error {
			if user != "manager" {
				return &admin.HTTPError{Status: 403, Message: "Managers only."}
			}

			return nil
		},
	}}
	byToken := func(r *web.Request) any { return r.BearerToken() } // the host's token lookup
	asPanel := mcp.MiddlewareFunc(func(c *mcp.Call, next mcp.Next) (any, error) {
		if err := panel.Admits(c.Request, c.Request.Context().Value(exampleUserKey{})); err != nil {
			return nil, err // answers the gate's status, 403 here
		}

		return next(c)
	})
	_ = mcp.NewAPI(mcp.APIConfig{
		Prefix:       "crm",
		Authenticate: byToken,
		WithUser: func(ctx context.Context, user any) context.Context {
			return context.WithValue(ctx, exampleUserKey{}, user)
		},
		Middleware: []mcp.Middleware{asPanel},
		Ops: func(o *mcp.Ops) {
			o.Prefix("deals").Read("count", "Count open deals.", func(*web.Request, struct{}) (int, error) { return 3, nil })
		},
	})
}
