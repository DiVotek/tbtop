package panel

import (
	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/auth"
	"go.laravel.com/web"
)

type loginInput struct {
	Email    string `json:"email"`
	Password string `json:"password"`
	Remember bool   `json:"remember"`
}

// loginPage is the panel's sign-in screen, authored in the DSL like every other
// page, so it renders in the admin's own center shell whether the visitor lands
// on it directly or arrives after "Sign out". The submit signs in through
// ActionCtx.Request, the framework request that carries the session.
func loginPage() *admin.Page {
	return &admin.Page{
		Path:       "login",
		Title:      "Sign in",
		Layout:     "center",
		Public:     true,
		Middleware: []web.Middleware{auth.RedirectIfAuthenticated{}},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Stack(
				s.DisplayText("Sign in").Variant("heading"),
				s.FormFor[loginInput]("login",
					s.Text("email").Label("Email").Required().Rules("email"),
					s.Password("password").Label("Password").Required(),
					s.Checkbox("remember").Label("Remember me"),
					s.ActionsRow(s.Action("submit").Label("Sign in").Color(admin.ColorPrimary).Submit()),
				).GuardUnsaved(false).Record(loginInput{}).OnSubmit(signIn),
			), nil
		},
	}
}

// signIn checks the credentials; a mismatch comes back from auth.Attempt as a
// *web.InputError on "email", which the panel shows under that field.
func signIn(ctx *admin.ActionCtx, in loginInput) (admin.Outcome, error) {
	if err := auth.Attempt(ctx.Request, in.Email, in.Password, in.Remember); err != nil {
		return nil, err
	}
	if intended, ok := ctx.Request.Session().Pull[string]("url.intended"); ok && intended != "" {
		return admin.Redirect(intended), nil
	}

	return admin.Redirect("/admin"), nil
}
