package mcp_test

import (
	"strings"
	"testing"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/mcp"
	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/laraveltest"
	"go.laravel.com/web"
)

func panel(paths ...string) *admin.Panel {
	p := &admin.Panel{Prefix: "/admin", AllowGuests: true}
	for _, path := range paths {
		p.Pages = append(p.Pages, &admin.Page{Path: path})
	}

	return p
}

func start(server *mcp.Server) error {
	_, err := laravel.New(laravel.Options{Config: laraveltest.Config(), Env: config.NewEnv(nil), Packages: []laravel.Package{server}})

	return err
}

func TestAServerWithoutAuthenticateDoesNotStart(t *testing.T) {
	err := start(mcp.New(panel("posts"), mcp.Config{}))
	if err == nil || !strings.Contains(err.Error(), "Authenticate is required") {
		t.Fatalf("got %v", err)
	}
}

func TestAPageOnTheMCPPathDoesNotStart(t *testing.T) {
	err := start(mcp.New(panel("mcp"), mcp.Config{Authenticate: func(*web.Request) any { return nil }}))
	if err == nil || !strings.Contains(err.Error(), "collides with the MCP server") {
		t.Fatalf("got %v", err)
	}
}

func TestAGuestTokenAnswers401(t *testing.T) {
	p := panel("posts")
	client := laraveltest.New(t, laravel.Options{Packages: []laravel.Package{
		admin.New(p),
		mcp.New(p, mcp.Config{Authenticate: func(*web.Request) any { return nil }}),
	}})

	client.PostJSON("/api/admin/mcp", map[string]any{"jsonrpc": "2.0", "id": 1, "method": "ping"}).AssertUnauthorized()
}
