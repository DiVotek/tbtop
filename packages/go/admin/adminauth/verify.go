package adminauth

import (
	"context"
	"crypto/sha1"
	"crypto/subtle"
	"encoding/hex"
	"errors"
	"fmt"
	"net/http"
	"strconv"
	"time"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/auth"
	"go.laravel.com/inertia"
	"go.laravel.com/mail"
	"go.laravel.com/rate"
	"go.laravel.com/urls"
	"go.laravel.com/web"
)

const verificationLifetime = time.Hour

// verificationPage is where an unverified user lands from every other panel
// page: it mails the signed link on request, and offers the profile (to fix a
// mistyped address) and a way out.
func (a *Auth[U]) verificationPage() *admin.Page {
	return &admin.Page{
		Path:        "verify-email",
		Name:        EmailVerificationPage,
		TitleFn:     func(ctx *admin.PageCtx) string { return ctx.Trans("auth.verify.title") },
		Layout:      "center",
		HideFromMCP: true,
		View: func(s *admin.S, ctx *admin.PageCtx) (admin.Node, error) {
			user, err := a.signedIn(ctx.Request)
			if err != nil {
				return nil, err
			}
			verifiable := any(*user).(auth.MustVerifyEmail)
			if verifiable.HasVerifiedEmail() {
				return s.Stack(
					s.DisplayText(ctx.Trans("auth.verify.verified")).Variant("heading"),
					s.ActionsRow(s.Action("continue").Label(ctx.Trans("auth.verify.continue")).Color(admin.ColorPrimary).URL(a.root())),
				), nil
			}
			actions := []*admin.ActionBuilder{s.Action("send").Label(ctx.Trans("auth.verify.send")).Color(admin.ColorPrimary).Handle(a.resendVerification)}
			if a.servesProfile() {
				actions = append(actions, s.Action("profile").Label(ctx.Trans("auth.profile.title")).URL(a.url("profile")).Link())
			}
			actions = append(actions, s.Action("logout").Label(ctx.Trans("auth.verify.logout")).Link().Handle(a.logout))

			return s.Stack(
				s.DisplayText(ctx.Trans("auth.verify.title")).Variant("heading"),
				s.DisplayText(ctx.Trans("auth.verify.prompt", "email", verifiable.EmailForVerification())),
				s.ActionsRow(actions...),
			), nil
		},
	}
}

// resendVerification mails the link, throttled per user: the mail goes to
// the user's own address, so the limit guards the mailer, not a secret.
func (a *Auth[U]) resendVerification(ctx *admin.ActionCtx) (admin.Outcome, error) {
	r := ctx.Request
	user, err := a.signedIn(r)
	if err != nil {
		return nil, err
	}
	if any(*user).(auth.MustVerifyEmail).HasVerifiedEmail() {
		return admin.NewEffects().Redirect(a.root()), nil
	}
	_, err = rate.Attempt(r, "tbtop-verify|"+identity(user), rate.PerMinute(a.maxVerificationEmails()))
	if tooMany, ok := errors.AsType[*rate.TooManyAttemptsError](err); ok {
		return admin.NewEffects().Notify(ctx.Trans("auth.verify.throttle", "seconds", seconds(tooMany.RetryAfter)), "error"), nil
	}
	if err != nil {
		return nil, err
	}
	if err := a.sendVerification(r, user); err != nil {
		return nil, err
	}

	return admin.NewEffects().Notify(ctx.Trans("auth.verify.sent")), nil
}

// logout is the verification page's own way out: the page has no user menu.
func (a *Auth[U]) logout(ctx *admin.ActionCtx) (admin.Outcome, error) {
	if err := auth.Logout(ctx.Request); err != nil {
		return nil, err
	}

	return admin.NewEffects().Redirect(a.root()), nil
}

// SendVerificationLink mails user a signed link to the panel's verification
// route, valid for an hour: for host code, after a registration of its own.
// It does nothing for a user already verified, and fails when the panel does
// not verify emails.
func (a *Auth[U]) SendVerificationLink(r *web.Request, user *U) error {
	if a.panel == nil || !a.verifies() {
		return errors.New("adminauth: the panel does not verify emails: U must implement auth.MustVerifyEmail, without WithoutEmailVerification")
	}

	return a.sendVerification(r, user)
}

func (a *Auth[U]) sendVerification(r *web.Request, user *U) error {
	verifiable := any(*user).(auth.MustVerifyEmail)
	if verifiable.HasVerifiedEmail() {
		return nil
	}
	link, err := urls.TemporarySignedRoute(r, a.route(VerifyEmailLink), verificationLifetime,
		"id", verifiable.AuthIdentifier(), "hash", emailHash(verifiable.EmailForVerification()))
	if err != nil {
		return err
	}

	return a.deliverVerification(r, user, link)
}

func (a *Auth[U]) deliverVerification(ctx context.Context, user *U, link string) error {
	if a.MailVerificationLink != nil {
		return a.MailVerificationLink(ctx, user, link)
	}
	recipient, ok := any(user).(mail.Recipient)
	if !ok {
		return fmt.Errorf("adminauth: the verification mail goes to %T's MailAddress: implement mail.Recipient on it, or set Auth.MailVerificationLink", user)
	}

	return mail.To(recipient).Queue(ctx, auth.VerificationEmail{URL: link})
}

// verifyLinkPage is the signed link in the mail. It never renders: its
// middleware checks the link against the signed-in user, marks the email
// verified and redirects, as a page View has no side effects.
func (a *Auth[U]) verifyLinkPage() *admin.Page {
	return &admin.Page{
		Path:        "verify-email/{id}/{hash}",
		Name:        VerifyEmailLink,
		HideFromMCP: true,
		Public:      true,
		Middleware:  []web.Middleware{verifyLink[U]{a: a}},
	}
}

type verifyLink[U auth.Authenticatable] struct{ a *Auth[U] }

// Handle verifies the link; a guest signs in first and comes back to it.
func (m verifyLink[U]) Handle(r *web.Request, _ web.Next) *web.Response {
	a := m.a
	if r.Method != http.MethodGet && r.Method != http.MethodHead {
		return web.Abort(http.StatusMethodNotAllowed)
	}
	if _, err := rate.Attempt(r, "tbtop-verify-link|"+r.IP(), rate.PerMinute(6)); err != nil {
		return web.Fail(err)
	}
	user := a.user(r)
	if user == nil {
		r.Session().Put("url.intended", r.FullURL())

		return web.Redirect(a.panel.LoginPath)
	}
	if err := a.checkVerifyLink(r, user); err != nil {
		return web.Fail(err)
	}
	if !any(*user).(auth.MustVerifyEmail).HasVerifiedEmail() {
		verifier, ok := a.Users.(auth.EmailVerifier[U])
		if !ok {
			return web.Fail(fmt.Errorf("adminauth: %T has no MarkEmailAsVerified: add one, or embed auth.ModelUsers", a.Users))
		}
		if err := verifier.MarkEmailAsVerified(r, user); err != nil {
			return web.Fail(err)
		}
	}
	ctx, err := a.panel.Ctx(r)
	if err != nil {
		return web.Fail(err)
	}
	inertia.Flash(r, "tbtop.effects", admin.NewEffects().Notify(ctx.Trans("auth.verify.verified")).List())
	if intended, ok := r.Session().Pull[string]("url.intended"); ok && intended != "" {
		return web.Redirect(intended)
	}

	return web.Redirect(a.root())
}

// checkVerifyLink is nil for an unexpired, untampered link of user's current
// email; else a 403.
func (a *Auth[U]) checkVerifyLink(r *web.Request, user *U) error {
	if err := urls.Verify(r, r.URL); err != nil {
		return &web.Error{Status: http.StatusForbidden, Message: "This verification link is invalid or has expired.", Err: err}
	}
	verifiable := any(*user).(auth.MustVerifyEmail)
	same := func(name, want string) int {
		return subtle.ConstantTimeCompare([]byte(r.PathValue(name)), []byte(want))
	}
	if same("id", verifiable.AuthIdentifier())&same("hash", emailHash(verifiable.EmailForVerification())) != 1 {
		return &web.Error{Status: http.StatusForbidden, Message: "This verification link is invalid."}
	}

	return nil
}

func emailHash(email string) string {
	sum := sha1.Sum([]byte(email))

	return hex.EncodeToString(sum[:])
}

func seconds(wait time.Duration) string {
	return strconv.FormatInt(int64(max((wait+time.Second-1)/time.Second, 1)), 10)
}

// requireVerifiedEmail sends an unverified user from every panel route to the
// verification page; the page, its link, the profile and logout stay open.
type requireVerifiedEmail[U auth.Authenticatable] struct{ a *Auth[U] }

// Handle lets guests and verified users through.
func (m requireVerifiedEmail[U]) Handle(r *web.Request, next web.Next) *web.Response {
	a := m.a
	path, ok := a.panelPath(r)
	if !ok || under(path, "verify-email") || (a.servesProfile() && under(path, "profile")) || isLogout(r, path) {
		return next(r)
	}
	user := a.user(r)
	if user == nil || any(*user).(auth.MustVerifyEmail).HasVerifiedEmail() {
		return next(r)
	}
	if r.ExpectsJSON() {
		return web.Fail(&web.Error{Status: http.StatusForbidden, Message: "Your email address is not verified."})
	}
	if r.Method == http.MethodGet {
		r.Session().Put("url.intended", r.FullURL())
	}

	return web.Redirect(a.url("verify-email"))
}

func isLogout(r *web.Request, path string) bool {
	return path == "logout" && r.Method == http.MethodPost
}
