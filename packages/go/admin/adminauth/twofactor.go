package adminauth

import (
	"errors"
	"net/http"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/auth"
	"go.laravel.com/web"
)

// ChallengeInput is the challenge form's input: a code from the
// authenticator app, or a recovery code.
type ChallengeInput struct {
	Code string `json:"code"`
}

// challengePage is the second sign-in step, open to whoever owes a code.
func (a *Auth[U]) challengePage() *admin.Page {
	return &admin.Page{
		Path:       "two-factor-challenge",
		Name:       TwoFactorPage,
		TitleFn:    func(ctx *admin.PageCtx) string { return ctx.Trans("auth.two_factor.title") },
		Layout:     "center",
		Public:     true,
		Middleware: []web.Middleware{ensureChallengePending[U]{a: a}},
		View: func(s *admin.S, ctx *admin.PageCtx) (admin.Node, error) {
			return s.Stack(
				s.DisplayText(ctx.Trans("auth.two_factor.title")).Variant("heading"),
				s.DisplayText(ctx.Trans("auth.two_factor.prompt")).Variant("muted"),
				s.FormFor[ChallengeInput]("challenge",
					// Text, not otp: an otp field takes six digits and would refuse recovery codes.
					s.Text("code").Label(ctx.Trans("auth.two_factor.code")).Required().Rules("string", "max:64").
						Placeholder(ctx.Trans("auth.two_factor.code_placeholder")),
					s.ActionsRow(s.Action("submit").Label(ctx.Trans("auth.two_factor.verify")).Color(admin.ColorPrimary).Submit()),
				).GuardUnsaved(false).Record(ChallengeInput{}).OnSubmit(a.Challenge),
			), nil
		},
	}
}

// Challenge is the challenge form's core: throttle, check the code, sign the
// parked user in, renew the session. A lockout drops the parked sign-in, so
// more guesses need the password again.
func (a *Auth[U]) Challenge(ctx *admin.ActionCtx, in ChallengeInput) (admin.Outcome, error) {
	r := ctx.Request
	sessions := a.twoFactorSession(r)
	user, err := sessions.challengedUser()
	if err != nil {
		return nil, err
	}
	if user == nil {
		return nil, fieldError("code", ctx.Trans("auth.two_factor.expired"))
	}
	if err := a.factors().verify(ctx, user, in.Code, true); err != nil {
		if errors.Is(err, errLockedOut) {
			sessions.forgetParked()
		}

		return nil, err
	}
	// A parked sign-in completes here; a user a remember cookie signed in
	// already is.
	if current := a.user(r); current == nil || (*current).AuthIdentifier() != (*user).AuthIdentifier() {
		if err := auth.Login(r, user, sessions.remembers()); err != nil {
			return nil, err
		}
	} else {
		r.Session().Regenerate()
	}
	sessions.forgetParked()
	sessions.pass(user)

	return a.landing(ctx, user)
}

// ensureChallengePending keeps the challenge to those who owe a code; anyone
// else goes to the login, which sends a signed-in user on into the panel.
type ensureChallengePending[U auth.Authenticatable] struct{ a *Auth[U] }

// Handle lets a parked or unchallenged signed-in user through.
func (m ensureChallengePending[U]) Handle(r *web.Request, next web.Next) *web.Response {
	user, err := m.a.twoFactorSession(r).challengedUser()
	if err != nil {
		return web.Fail(err)
	}
	if user != nil {
		return next(r)
	}

	return web.Redirect(m.a.url("login"))
}

// requireTwoFactor sends a signed-in user with a second factor who has not
// passed it in this session (a remember cookie signed them in) to the
// challenge, from every panel route but the challenge and logout.
type requireTwoFactor[U auth.Authenticatable] struct{ a *Auth[U] }

// Handle lets guests, users without a factor and passed sessions through.
func (m requireTwoFactor[U]) Handle(r *web.Request, next web.Next) *web.Response {
	a := m.a
	path, ok := a.panelPath(r)
	if !ok || under(path, "two-factor-challenge") || isLogout(r, path) {
		return next(r)
	}
	user := a.user(r)
	if user == nil || a.twoFactorSession(r).hasPassed(user) {
		return next(r)
	}
	enabled, err := a.factors().enabled(r, user)
	if err != nil {
		return web.Fail(err)
	}
	if !enabled {
		return next(r)
	}
	if r.ExpectsJSON() {
		ctx, err := a.panel.Ctx(r)
		if err != nil {
			return web.Fail(err)
		}

		return web.Fail(&web.Error{Status: http.StatusForbidden, Message: ctx.Trans("auth.two_factor.required")})
	}
	// Only a page visit is worth resuming after the challenge; a bounced POST
	// would replay as a bare GET.
	if r.Method == http.MethodGet {
		r.Session().Put("url.intended", r.FullURL())
	}

	return web.Redirect(a.url("two-factor-challenge"))
}
