package commands

import (
	"context"
	"fmt"

	laravel "go.laravel.com"
	"go.laravel.com/console"
	"go.laravel.com/model"

	"app/models"
)

// MCPToken mints a bearer token an agent sends to the panel's MCP server.
type MCPToken struct{}

func (*MCPToken) Name() string        { return "admin:mcp-token" }
func (*MCPToken) Description() string { return "Issue an MCP token for a user of the admin panel" }

func (*MCPToken) Arguments() []laravel.Argument {
	return []laravel.Argument{{Name: "email", Description: "The user the agent acts as", Required: true}}
}

func (*MCPToken) Run(ctx context.Context, c *console.Console) error {
	email := c.Args[0]
	user, err := model.Query[models.User]().WhereEq("email", email).First(ctx)
	if err != nil {
		return fmt.Errorf("no user with email %q: %w", email, err)
	}
	token, err := models.IssueToken(ctx, user.ID, "mcp")
	if err != nil {
		return err
	}
	c.Success("Send it as Authorization: Bearer <token> to POST /api/admin/mcp.")
	c.Line(token)

	return nil
}
