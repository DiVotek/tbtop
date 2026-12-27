// Package adminauth is the panel's own sign-in screens, the Go side of the PHP
// package's `admin:install --auth` (and --2fa, --profile): login, forgot and
// reset password, the profile page, email verification and an opt-in second
// factor (TOTP with recovery codes). Every screen is an admin page built in
// the DSL, so it renders in the panel's own center shell.
//
// List it in the panel's Packages, with the host's user type:
//
//	panel := &admin.Panel{
//		Prefix:   "/admin",
//		Packages: []admin.Package{&adminauth.Auth[models.User]{TwoFactor: true}},
//	}
//
// The web group must authenticate U through the session (auth.Session[U]),
// as for any Laravel for Go sign-in. Auth fills Panel.User, LoginPath and
// Logout when the host left them empty, adds the profile to the user menu,
// and checks the second factor and the email on every panel route.
//
// The pages are named like any other: "login", "forgot-password",
// "reset-password", "profile", "verify-email", "verify-email.verify" and
// "two-factor-challenge"; change one with Panel.Modify, the way a PHP host
// edits its published subclass. The second factor needs TwoFactorMigration;
// email verification needs U to implement auth.MustVerifyEmail; the reset and
// verification mails need U to implement mail.Recipient (or MailResetLink and
// MailVerificationLink). The profile reads and writes U's Name and Email
// fields, stored in the name and email columns, keyed by id.
package adminauth

import (
	"context"
	"errors"
	"fmt"
	"reflect"
	"strings"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/auth"
	"go.laravel.com/db"
	"go.laravel.com/validation"
	"go.laravel.com/web"
)

// Route names of the pages within the panel ("admin.login" for panel admin).
const (
	LoginPage             = "login"
	ForgotPasswordPage    = "forgot-password"
	ResetPasswordPage     = "reset-password"
	ProfilePage           = "profile"
	EmailVerificationPage = "verify-email"
	VerifyEmailLink       = "verify-email.verify"
	TwoFactorPage         = "two-factor-challenge"
)

// Auth is the sign-in package of one panel, for users of type U. The zero
// value serves login, password reset, profile and, when U implements
// auth.MustVerifyEmail, email verification.
type Auth[U auth.Authenticatable] struct {
	// TwoFactor turns on the second factor (PHP --2fa): the login parks a
	// user who has one until the challenge passes, the profile can turn it on
	// and off, and every panel route sends a session that has not passed to
	// the challenge. Needs TwoFactorMigration.
	TwoFactor bool
	// ProfileOnly serves the profile page alone (PHP --profile), for a host
	// that signs users in on screens of its own.
	ProfileOnly bool
	// WithoutPasswordReset, WithoutProfile and WithoutEmailVerification leave
	// one part out, as deleting a published page does in PHP.
	WithoutPasswordReset     bool
	WithoutProfile           bool
	WithoutEmailVerification bool

	// Users finds and updates accounts for the reset and the second factor;
	// auth.ModelUsers[U] when nil. Set it when laravel.Options.Users registers
	// a provider of the host's own, so both agree on who may sign in.
	Users auth.Users[U]
	// MaxLoginAttempts are the failed sign-ins allowed per login and client
	// network per minute; 5 when zero. It can only lower the limit: since
	// go.laravel.com v0.6, auth.Validate holds its own five-per-minute cap.
	MaxLoginAttempts int
	// MaxVerificationEmails are the verification mails a user may ask for per
	// minute; 6 when zero.
	MaxVerificationEmails int
	// PasswordRules are the rules of a new password (reset and profile);
	// required, string, confirmed and min:8 when nil.
	PasswordRules []string
	// Login is what Users.FindForLogin gets from the login form; the email
	// when nil.
	Login func(ctx *admin.ActionCtx, in LoginInput) string
	// AfterAuthenticated runs once the user is signed in, after the second
	// factor too: a URL it returns wins over RedirectTo.
	AfterAuthenticated func(ctx *admin.ActionCtx, user *U) (string, error)
	// RedirectTo is where a sign-in lands: the URL the guest was sent away
	// from, else the panel's root, when nil.
	RedirectTo func(ctx *admin.ActionCtx) string
	// MailResetLink and MailVerificationLink deliver the links; by default
	// they queue laravel-go's ResetPasswordEmail and VerificationEmail to the
	// user, which must implement mail.Recipient.
	MailResetLink        func(ctx context.Context, user *U, link string) error
	MailVerificationLink func(ctx context.Context, user *U, link string) error
	// Issuer is the account's label in the authenticator app; Panel.Brand
	// when empty.
	Issuer string

	panel *admin.Panel
}

// ExtendPanel adds the pages and the checks to p; admin.New calls it.
func (a *Auth[U]) ExtendPanel(p *admin.Panel) error {
	if a.panel != nil && a.panel != p {
		return errors.New("adminauth: one Auth serves one panel; give each panel its own")
	}
	if a.ProfileOnly && a.TwoFactor {
		return errors.New("adminauth: TwoFactor needs the login and challenge pages, which ProfileOnly leaves out")
	}
	if a.ProfileOnly && a.WithoutProfile {
		return errors.New("adminauth: ProfileOnly and WithoutProfile leave nothing to serve")
	}
	a.panel = p
	if a.Users == nil {
		a.Users = auth.ModelUsers[U]{}
	}
	if p.User == nil {
		p.User = func(r *web.Request) any { return auth.User[U](r.Context()) }
	}
	if !a.ProfileOnly {
		a.addSignIn(p)
	}
	if a.TwoFactor {
		p.Middleware = append(p.Middleware, requireTwoFactor[U]{a: a})
	}
	if a.verifies() {
		p.Pages = append(p.Pages, a.verificationPage(), a.verifyLinkPage())
		p.Middleware = append(p.Middleware, requireVerifiedEmail[U]{a: a})
	}
	if a.servesProfile() {
		if err := checkProfileFields[U](); err != nil {
			return err
		}
		p.Pages = append(p.Pages, a.profilePage())
		profile := admin.NavLink{
			LabelFn: func(ctx *admin.Ctx) string { return ctx.Trans("auth.profile.title") },
			URL:     a.url("profile"),
			Icon:    "user",
		}
		p.UserMenuItems = append([]admin.NavLink{profile}, p.UserMenuItems...)
	}

	return nil
}

func (a *Auth[U]) addSignIn(p *admin.Panel) {
	p.Pages = append(p.Pages, a.loginPage())
	if !a.WithoutPasswordReset {
		p.Pages = append(p.Pages, a.forgotPasswordPage(), a.resetPasswordPage())
	}
	if a.TwoFactor {
		p.Pages = append(p.Pages, a.challengePage())
	}
	if p.LoginPath == "" {
		p.LoginPath = a.url("login")
	}
	if p.Logout == nil {
		p.Logout = auth.Logout
	}
}

// verifies reports whether the panel checks emails: U can be verified and
// the host kept the part.
func (a *Auth[U]) verifies() bool {
	_, ok := any(*new(U)).(auth.MustVerifyEmail)

	return ok && !a.WithoutEmailVerification
}

func (a *Auth[U]) servesProfile() bool { return !a.WithoutProfile }

func (a *Auth[U]) servesReset() bool { return !a.ProfileOnly && !a.WithoutPasswordReset }

// prefix is the panel's URL prefix without a trailing slash.
func (a *Auth[U]) prefix() string { return strings.TrimRight(a.panel.Prefix, "/") }

// root is the panel's root URL, where a finished sign-in lands.
func (a *Auth[U]) root() string {
	if a.prefix() == "" {
		return "/"
	}

	return a.prefix()
}

func (a *Auth[U]) url(path string) string { return a.prefix() + "/" + path }

// id is the panel's ID, as its route names start with it.
func (a *Auth[U]) id() string {
	if a.panel.ID == "" {
		return "admin"
	}

	return a.panel.ID
}

// route is a page's absolute route name.
func (a *Auth[U]) route(page string) string { return a.id() + "." + page }

// panelPath is the request's path within the panel, false outside it.
func (a *Auth[U]) panelPath(r *web.Request) (string, bool) {
	prefix := a.prefix()
	if r.URL.Path != prefix && !strings.HasPrefix(r.URL.Path, prefix+"/") {
		return "", false
	}

	return strings.Trim(r.URL.Path[len(prefix):], "/"), true
}

// under reports whether path is page or one of its endpoints.
func under(path, page string) bool { return path == page || strings.HasPrefix(path, page+"/") }

// user is the signed-in user, nil for a guest.
func (a *Auth[U]) user(r *web.Request) *U { return auth.User[U](r.Context()) }

// maxLogins stays within auth.Validate's own cap, so the panel's translated
// message answers before the framework's.
func (a *Auth[U]) maxLogins() int { return min(positiveOr(a.MaxLoginAttempts, 5), 5) }

func (a *Auth[U]) maxVerificationEmails() int { return positiveOr(a.MaxVerificationEmails, 6) }

func (a *Auth[U]) passwordRules() []string {
	if a.PasswordRules != nil {
		return a.PasswordRules
	}

	return []string{"required", "string", "confirmed", "min:8"}
}

func positiveOr(value, fallback int) int {
	if value > 0 {
		return value
	}

	return fallback
}

// identity names a user across sessions: the type and the ID.
func identity[U auth.Authenticatable](user *U) string {
	return reflect.TypeFor[U]().String() + "|" + (*user).AuthIdentifier()
}

// fieldError is a validation error on one field, as the panel shows it.
func fieldError(field, message string) error {
	return &web.InputError{Fields: validation.Errors{{Field: field, Messages: []string{message}}}}
}

// stringField reads the string field name of user, "" when U has none.
func stringField[U any](user *U, name string) string {
	v := reflect.ValueOf(user).Elem()
	if v.Kind() != reflect.Struct {
		return ""
	}
	f := v.FieldByName(name)
	if !f.IsValid() || f.Kind() != reflect.String {
		return ""
	}

	return f.String()
}

// userTable is U's table, as the model package names it: TableName(), else
// the type's name in snake case and plural.
func userTable[U any]() string {
	if named, ok := any(new(U)).(interface{ TableName() string }); ok {
		return named.TableName()
	}

	return db.TableName(reflect.TypeFor[U]().Name())
}

// userRow is user's row in U's table, by the id column as auth.ModelUsers
// finds it. Columns the struct lacks (the second factor's) are reached here,
// not through the model, which refuses them.
func userRow[U auth.Authenticatable](user *U) *db.Query {
	return db.Table(userTable[U]()).WhereEq("id", (*user).AuthIdentifier())
}

// checkProfileFields fails on a U the profile cannot edit.
func checkProfileFields[U any]() error {
	t := reflect.TypeFor[U]()
	for _, name := range []string{"Name", "Email"} {
		f, ok := t.FieldByName(name)
		if !ok || f.Type.Kind() != reflect.String {
			return fmt.Errorf("adminauth: the profile edits %s.%s, a string field; add it or set WithoutProfile", t, name)
		}
	}

	return nil
}
