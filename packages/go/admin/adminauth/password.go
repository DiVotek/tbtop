package adminauth

import (
	"context"
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"time"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/auth"
	"go.laravel.com/cache"
	"go.laravel.com/crypt"
	"go.laravel.com/date"
	"go.laravel.com/hash"
	"go.laravel.com/inertia"
	"go.laravel.com/mail"
	"go.laravel.com/rate"
	"go.laravel.com/urls"
	"go.laravel.com/web"
)

const (
	resetLifetime = time.Hour
	resendWindow  = time.Minute
)

// ForgotInput is the forgot-password form's input.
type ForgotInput struct {
	Email string `json:"email"`
}

// ResetInput is the reset-password form's input.
type ResetInput struct {
	Email                string `json:"email"`
	Password             string `json:"password"`
	PasswordConfirmation string `json:"password_confirmation"`
}

// resetEntry is what the cache keeps of a reset token: a signature of the
// token and the email, never the token itself.
type resetEntry struct {
	Signature string `json:"signature"`
	Created   int64  `json:"created"`
}

func (a *Auth[U]) forgotPasswordPage() *admin.Page {
	return a.authPage("forgot-password", ForgotPasswordPage, "auth.forgot.title", func(s *admin.S, ctx *admin.PageCtx) (admin.Node, error) {
		return s.Stack(
			s.DisplayText(ctx.Trans("auth.forgot.title")).Variant("heading"),
			s.FormFor[ForgotInput]("forgot",
				s.Text("email").Label(ctx.Trans("auth.login.email")).Required().Rules("email"),
				s.ActionsRow(
					s.Action("submit").Label(ctx.Trans("auth.forgot.submit")).Color(admin.ColorPrimary).Submit(),
					s.Action("back").Label(ctx.Trans("auth.forgot.back")).URL(a.url("login")).Link(),
				),
			).GuardUnsaved(false).Record(ForgotInput{}).OnSubmit(a.SendLink),
		), nil
	})
}

// SendLink is the forgot-password form's core. Every outcome but the per-IP
// throttle answers the same, so the form never tells which accounts exist.
func (a *Auth[U]) SendLink(ctx *admin.ActionCtx, in ForgotInput) (admin.Outcome, error) {
	r := ctx.Request
	if _, err := rate.Attempt(r, "tbtop-forgot|"+r.IP(), rate.PerMinute(5)); err != nil {
		if tooMany, ok := errors.AsType[*rate.TooManyAttemptsError](err); ok {
			return nil, tooMany.On("email", ctx.Trans("auth.forgot.throttle"))
		}

		return nil, err
	}
	user, err := a.findByEmail(r, in.Email)
	if err != nil {
		return nil, err
	}
	if user != nil {
		if err := a.issueResetLink(r, user, in.Email); err != nil {
			return nil, err
		}
	}

	return admin.NewEffects().Notify(ctx.Trans("auth.forgot.sent")).ResetForm(), nil
}

// issueResetLink stores a new token and sends its link, unless a link went
// out less than a minute ago.
func (a *Auth[U]) issueResetLink(r *web.Request, user *U, email string) error {
	key := a.resetKey(user)
	entry, ok, err := cache.Get[resetEntry](r, key)
	if err != nil {
		return err
	}
	now := date.Now(r)
	if ok && now.Sub(time.UnixMilli(entry.Created)) < resendWindow {
		return nil
	}
	token := randomHex(32)
	link, err := urls.Route(r, a.route(ResetPasswordPage), "token", token, "email", email)
	if err != nil {
		return err
	}
	signature, err := sign(r, token+"\n"+email)
	if err != nil {
		return err
	}
	if err := cache.Put(r, key, resetEntry{Signature: signature, Created: now.UnixMilli()}, resetLifetime); err != nil {
		return err
	}
	if err := a.sendResetLink(r, user, link); err != nil {
		if forget := cache.Forget(r, key); forget != nil {
			r.Report(forget)
		}

		return err
	}

	return nil
}

func (a *Auth[U]) sendResetLink(ctx context.Context, user *U, link string) error {
	if a.MailResetLink != nil {
		return a.MailResetLink(ctx, user, link)
	}
	recipient, ok := any(user).(mail.Recipient)
	if !ok {
		return fmt.Errorf("adminauth: the reset mail goes to %T's MailAddress: implement mail.Recipient on it, or set Auth.MailResetLink", user)
	}

	return mail.To(recipient).Queue(ctx, auth.ResetPasswordEmail{URL: link})
}

func (a *Auth[U]) resetPasswordPage() *admin.Page {
	return a.authPage("reset-password/{token}", ResetPasswordPage, "auth.reset.title", func(s *admin.S, ctx *admin.PageCtx) (admin.Node, error) {
		return s.Stack(
			s.DisplayText(ctx.Trans("auth.reset.title")).Variant("heading"),
			s.FormFor[ResetInput]("reset",
				s.Text("email").Label(ctx.Trans("auth.login.email")).Required().Rules("email"),
				s.Password("password").Label(ctx.Trans("auth.reset.password")).Rules(a.passwordRules()...),
				s.Password("password_confirmation").Label(ctx.Trans("auth.reset.confirm")).Required(),
				s.ActionsRow(s.Action("submit").Label(ctx.Trans("auth.reset.submit")).Color(admin.ColorPrimary).Submit()),
			).GuardUnsaved(false).Record(ResetInput{Email: ctx.Request.URL.Query().Get("email")}).OnSubmit(a.ResetPassword),
		), nil
	})
}

// ResetPassword is the reset form's core: it spends the token once, saves the
// password, rotates the remember token and ends the user's other sessions.
// An unknown email answers like a bad token, and failures are throttled per
// IP, five a minute.
func (a *Auth[U]) ResetPassword(ctx *admin.ActionCtx, in ResetInput) (admin.Outcome, error) {
	r := ctx.Request
	key := "tbtop-reset|" + r.IP()
	limit := rate.PerMinute(5)
	if err := throttled(r, key, limit, "email", ctx.Trans("auth.reset.throttle")); err != nil {
		return nil, err
	}
	user, err := a.spendResetToken(r, in.Email, ctx.Params["token"])
	if err != nil {
		return nil, err
	}
	if user == nil {
		if err := rate.Hit(r, key, limit); err != nil {
			return nil, err
		}

		return nil, fieldError("email", ctx.Trans("auth.reset.invalid"))
	}
	hashed, err := hash.From(r).Make(in.Password)
	if err != nil {
		return nil, err
	}
	if err := a.Users.UpdatePassword(r, user, hashed); err != nil {
		return nil, err
	}
	if err := a.Users.UpdateRememberToken(r, user, randomHex(30)); err != nil {
		return nil, err
	}
	if r.HasSession() {
		r.Session().DestroyOtherSessions((*user).AuthIdentifier())
	}

	inertia.Flash(r, "tbtop.effects", admin.NewEffects().Notify(ctx.Trans("auth.reset.done")).List())

	return admin.Redirect(a.url("login")), nil
}

// spendResetToken is the user whose live token this is, the token spent; nil
// for an unknown email, a wrong or old token, or one another request spent.
func (a *Auth[U]) spendResetToken(r *web.Request, email, token string) (*U, error) {
	user, err := a.findByEmail(r, email)
	if err != nil || user == nil || token == "" {
		return nil, err
	}
	entry, ok, err := cache.Get[resetEntry](r, a.resetKey(user))
	if err != nil || !ok || entry.Signature == "" {
		return nil, err
	}
	if date.Now(r).Sub(time.UnixMilli(entry.Created)) > resetLifetime {
		return nil, nil
	}
	want, err := sign(r, token+"\n"+email)
	if err != nil || !hmac.Equal([]byte(want), []byte(entry.Signature)) {
		return nil, err
	}
	spent, err := cache.CompareAndSwap(r, a.resetKey(user), entry, resetEntry{}, resendWindow)
	if err != nil || !spent {
		return nil, err
	}

	return user, nil
}

// findByEmail is the user with email: Users.FindByEmail where the provider
// has it (laravel-go v0.4), else FindForLogin, whose default column is email.
func (a *Auth[U]) findByEmail(ctx context.Context, email string) (*U, error) {
	if byEmail, ok := a.Users.(interface {
		FindByEmail(ctx context.Context, email string) (*U, error)
	}); ok {
		return byEmail.FindByEmail(ctx, email)
	}

	return a.Users.FindForLogin(ctx, email)
}

func (a *Auth[U]) resetKey(user *U) string {
	return "tbtop_password_reset:" + a.id() + ":" + (*user).AuthIdentifier()
}

// sign is an HMAC of value under the application's current key.
func sign(ctx context.Context, value string) (string, error) {
	encrypter, err := crypt.From(ctx)
	if err != nil {
		return "", err
	}
	mac := hmac.New(sha256.New, encrypter.Keys()[0])
	mac.Write([]byte(value))

	return hex.EncodeToString(mac.Sum(nil)), nil
}

func randomHex(bytes int) string {
	b := make([]byte, bytes)
	_, _ = rand.Read(b)

	return hex.EncodeToString(b)
}
