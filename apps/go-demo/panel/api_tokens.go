package panel

import (
	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/model"

	"app/models"
)

// tokenInput is what the new-token form submits.
type tokenInput struct {
	Name string `json:"name"`
}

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

			return s.Stack(
				s.DisplayText("API Tokens").Variant("heading"),
				s.DisplayText("Tokens for the panel's MCP server (POST /api/admin/mcp, Authorization: Bearer). "+
					"A new token is shown once.").Variant("muted"),
				s.FormFor[tokenInput]("token",
					s.Text("name").Label("Token name").Required().Rules("max:100"),
					s.ActionsRow(s.Action("create").Label("Create token").Color(admin.ColorPrimary).Submit()),
				).Record(tokenInput{}).OnSubmit(func(ctx *admin.ActionCtx, in tokenInput) (admin.Outcome, error) {
					token, err := models.IssueToken(ctx, user.ID, in.Name)
					if err != nil {
						return nil, err
					}

					return admin.NewEffects().
						Notify("Token created. Copy it now: it is not shown again.").
						CopyToClipboard(token).
						RefreshTable("tokens").
						ResetForm("token"), nil
				}),
				// Only the user's own tokens: revoking another's answers 404.
				s.TableFor[models.Token]("tokens").
					Scope(func(q *model.Builder[models.Token]) *model.Builder[models.Token] {
						return q.WhereEq("user_id", user.ID)
					}).
					Columns(
						admin.Col("name").Label("Name"),
						admin.Col("last_used_at").Label("Last used").Datetime(),
						admin.Col("created_at").Label("Created").Datetime(),
					).DefaultSort("created_at", admin.Desc).
					EmptyState("No tokens yet", "Create one above to connect an agent.", "key").
					RowActions(s.RowAction("revoke", revokeToken).Label("Revoke").Color(admin.ColorDanger).
						Confirm("Revoke this token?", "Agents using it lose access.")),
			), nil
		},
	}
}

// revokeToken deletes one of the signed-in user's tokens. The table's Scope
// already keeps other users' rows out (404); the owner check repeats it here so
// the action stays safe on its own.
func revokeToken(ctx *admin.ActionCtx, token models.Token) (*admin.Effects, error) {
	if user, ok := ctx.User.(*models.User); !ok || user == nil || token.UserID != user.ID {
		return nil, &admin.HTTPError{Status: 404, Message: "Not Found"}
	}
	if err := model.Delete(ctx, &token); err != nil {
		return nil, err
	}

	return admin.NewEffects().Notify("Token revoked.").RefreshTable(), nil
}
