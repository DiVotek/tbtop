package adminauth

import (
	"errors"
	"strings"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/auth"
	"go.laravel.com/rate"
	"go.laravel.com/str"
	"go.laravel.com/web"
)

// LoginInput is the login form's input.
type LoginInput struct {
	Email    string `json:"email"`
	Password string `json:"password"`
	Remember bool   `json:"remember"`
}

// authPage is the shell of the public sign-in screens: center layout, no
// MCP, and a signed-in user is sent into the panel.
func (a *Auth[U]) authPage(path, name, titleKey string, view func(s *admin.S, ctx *admin.PageCtx) (admin.Node, error)) *admin.Page {
	return &admin.Page{
		Path:       path,
		Name:       name,
		TitleFn:    func(ctx *admin.PageCtx) string { return ctx.Trans(titleKey) },
		Layout:     "center",
		Public:     true,
		Middleware: []web.Middleware{redirectSignedIn[U]{a: a}},
		View:       view,
	}
}

func (a *Auth[U]) loginPage() *admin.Page {
	return a.authPage("login", LoginPage, "auth.login.title", func(s *admin.S, ctx *admin.PageCtx) (admin.Node, error) {
		actions := []*admin.ActionBuilder{s.Action("submit").Label(ctx.Trans("auth.login.submit")).Color(admin.ColorPrimary).Submit()}
		if a.servesReset() {
			actions = append(actions, s.Action("forgot").Label(ctx.Trans("auth.login.forgot")).URL(a.url("forgot-password")).Link())
		}

		return s.Stack(
			s.DisplayText(ctx.Trans("auth.login.title")).Variant("heading"),
			s.FormFor[LoginInput]("login",
				s.Text("email").Label(ctx.Trans("auth.login.email")).Required().Rules("email"),
				s.Password("password").Label(ctx.Trans("auth.login.password")).Required(),
				s.Checkbox("remember").Label(ctx.Trans("auth.login.remember")),
				s.ActionsRow(actions...),
			).GuardUnsaved(false).Record(LoginInput{}).OnSubmit(a.Authenticate),
		), nil
	})
}

// Authenticate is the login form's core: throttle, check the password, sign
// in (or park a user with a second factor for the challenge), renew the
// session. A host that rebuilds the login page's View submits to it.
func (a *Auth[U]) Authenticate(ctx *admin.ActionCtx, in LoginInput) (admin.Outcome, error) {
	r := ctx.Request
	login := in.Email
	if a.Login != nil {
		login = a.Login(ctx, in)
	}
	key := "tbtop-login|" + strings.ToLower(str.ASCII(strings.TrimSpace(login))) + "|" + r.IPNetwork()
	limit := rate.PerMinute(a.maxLogins())
	if err := throttled(r, key, limit, "email", ctx.Trans("auth.login.throttle")); err != nil {
		return nil, err
	}
	user, err := auth.Validate[U](r, login, in.Password)
	if err != nil {
		return nil, err
	}
	if user == nil {
		if err := rate.Hit(r, key, limit); err != nil {
			return nil, err
		}

		return nil, fieldError("email", ctx.Trans("auth.login.failed"))
	}
	if err := rate.Clear(r, key); err != nil {
		return nil, err
	}
	sessions := a.twoFactorSession(r)
	// A sign-in parked earlier in this browser must not outlive this one:
	// the challenge would complete it.
	sessions.forgetParked()
	parked, err := a.parkForChallenge(r, sessions, user, in.Remember)
	if err != nil {
		return nil, err
	}
	if parked {
		return admin.Redirect(a.url("two-factor-challenge")), nil
	}
	if err := auth.Login(r, user, in.Remember); err != nil {
		return nil, err
	}

	return a.landing(ctx, user)
}

// parkForChallenge parks user for the two-factor challenge when TwoFactor is on
// and the user has a factor enabled, and reports whether it did.
func (a *Auth[U]) parkForChallenge(r *web.Request, sessions twoFactorSession[U], user *U, remember bool) (bool, error) {
	if !a.TwoFactor {
		return false, nil
	}
	enabled, err := a.factors().enabled(r, user)
	if err != nil || !enabled {
		return false, err
	}
	r.Session().Regenerate()
	sessions.park(user, remember)

	return true, nil
}

// landing is where a finished sign-in goes: AfterAuthenticated's URL, else
// RedirectTo.
func (a *Auth[U]) landing(ctx *admin.ActionCtx, user *U) (admin.Outcome, error) {
	if a.AfterAuthenticated != nil {
		to, err := a.AfterAuthenticated(ctx, user)
		if err != nil || to != "" {
			return admin.Redirect(to), err
		}
	}
	if a.RedirectTo != nil {
		return admin.Redirect(a.RedirectTo(ctx)), nil
	}
	if intended, ok := ctx.Request.Session().Pull[string]("url.intended"); ok && intended != "" {
		return admin.Redirect(intended), nil
	}

	return admin.Redirect(a.root()), nil
}

// throttled answers an exhausted limit with message on field, its :seconds
// filled; nil while attempts remain. It records nothing.
func throttled(r *web.Request, key string, limit rate.Limit, field, message string) error {
	_, err := rate.Check(r, key, limit)
	if tooMany, ok := errors.AsType[*rate.TooManyAttemptsError](err); ok {
		return tooMany.On(field, message)
	}

	return err
}

// redirectSignedIn sends a signed-in user from a sign-in screen into the
// panel, where laravel-go's RedirectIfAuthenticated would pick the app's
// dashboard route.
type redirectSignedIn[U auth.Authenticatable] struct{ a *Auth[U] }

// Handle lets guests through.
func (m redirectSignedIn[U]) Handle(r *web.Request, next web.Next) *web.Response {
	if m.a.user(r) == nil {
		return next(r)
	}

	return web.Redirect(m.a.root())
}
