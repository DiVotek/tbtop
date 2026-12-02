package panel

import (
	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/db"

	"app/models"
)

// apiTokensPage lists the signed-in user's MCP tokens and mints new ones; it is
// linked from the profile dropdown via Panel.UserMenuItems.
func apiTokensPage() *admin.Page {
	return &admin.Page{
		Path:  "api-tokens",
		Title: "API Tokens",
		View: func(s *admin.S, page *admin.PageCtx) (admin.Node, error) {
			user, ok := page.User.(*models.User)
			if !ok || user == nil {
				return nil, &admin.HTTPError{Status: 403, Message: "Forbidden"}
			}
			mine := func() *db.Query { return db.Table("personal_access_tokens").WhereEq("user_id", user.ID) }

			return s.Stack(
				s.DisplayText("API Tokens").Variant("heading"),
				s.DisplayText("Tokens for the panel's MCP server (POST /api/admin/mcp, Authorization: Bearer). "+
					"A new token is shown once.").Variant("muted"),
				s.Form("token",
					s.Text("name").Label("Token name").Required().Rules("max:100"),
					s.ActionsRow(s.Action("create").Label("Create token").Color(admin.ColorPrimary).Submit()),
				).Record(map[string]any{"name": ""}).OnSubmit(func(ctx *admin.ActionCtx, _ map[string]any) (admin.Outcome, error) {
					token, err := models.IssueToken(ctx, user.ID, admin.ToString(ctx.Form["name"]))
					if err != nil {
						return nil, err
					}

					return admin.NewEffects().
						Notify("Token created. Copy it now: it is not shown again.").
						CopyToClipboard(token).
						RefreshTable("tokens").
						ResetForm("token"), nil
				}),
				s.Table("tokens").Source(admin.TableSource{Table: "personal_access_tokens"}).Columns(
					admin.Col("name").Label("Name"),
					admin.Col("last_used_at").Label("Last used").Datetime(),
					admin.Col("created_at").Label("Created").Datetime(),
				).DefaultSort("created_at", admin.Desc).
					EmptyState("No tokens yet", "Create one above to connect an agent.", "key").
					RowActions(s.DeleteAction(func(ctx *admin.ActionCtx) (*admin.Effects, error) {
						_, err := mine().WhereEq("id", ctx.Row["id"]).Delete(ctx)

						return nil, err
					}, "revoke").Label("Revoke")).
					Query(func(*admin.Ctx) (any, error) { return mine(), nil }),
			), nil
		},
	}
}
