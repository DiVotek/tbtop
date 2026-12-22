package feature_test

import (
	"crypto/hmac"
	"crypto/sha1"
	"encoding/base32"
	"encoding/binary"
	"fmt"
	"net/url"
	"strings"
	"testing"

	"go.laravel.com/auth"
	"go.laravel.com/crypt"
	"go.laravel.com/db"
	"go.laravel.com/hash"
	"go.laravel.com/laraveltest"
	"go.laravel.com/mail"
	"go.laravel.com/mailtest"

	"app/tests"
)

/* The package's sign-in screens (adminauth) as the demo serves them:
password reset, profile, email verification and the second factor. */

func signIn(client *laraveltest.Client, email, password string) {
	client.From("/admin/login").PostJSON("/admin/login/forms/login", map[string]any{"email": email, "password": password})
}

func TestTheLoginOffersThePasswordReset(t *testing.T) {
	client := tests.New(t)

	client.Get("/admin/login").AssertOK().AssertProp("tbtop.user", nil)
	client.Get("/admin/forgot-password").AssertOK().AssertInertia("admin/page").AssertProp("layout", "center")
}

func TestAForgottenPasswordIsResetThroughTheMailedLink(t *testing.T) {
	client := tests.New(t)
	client.Seed("database")
	sent := mailtest.New(client)

	client.From("/admin/forgot-password").
		PostJSON("/admin/forgot-password/forms/forgot", map[string]any{"email": "admin@admin.com"}).
		AssertRedirect("/admin/forgot-password")
	queued := sent.Queued[auth.ResetPasswordEmail]()
	if len(queued) != 1 || !queued[0].HasTo("admin@admin.com") {
		t.Fatalf("queued %d reset mails", len(queued))
	}
	link, err := url.Parse(queued[0].Mailable.URL)
	if err != nil || !strings.HasPrefix(link.Path, "/admin/reset-password/") || link.Query().Get("email") != "admin@admin.com" {
		t.Fatalf("reset link %q", queued[0].Mailable.URL)
	}

	client.Get(link.RequestURI()).AssertOK().AssertProp("title", "Reset password")
	reset := map[string]any{"email": "admin@admin.com", "password": "new-password", "password_confirmation": "new-password"}
	client.From(link.Path).PostJSON(link.Path+"/forms/reset", reset).AssertRedirect("/admin/login")

	signIn(client, "admin@admin.com", "password")
	client.Get("/admin").AssertRedirect("/admin/login")
	client.From("/admin/login").
		PostJSON("/admin/login/forms/login", map[string]any{"email": "admin@admin.com", "password": "new-password"}).
		AssertRedirect("/admin").
		AssertAuthenticated()

	// The token is spent.
	client.Post("/admin/logout", nil)
	reset["password"], reset["password_confirmation"] = "third-password", "third-password"
	client.From(link.Path).PostJSON(link.Path+"/forms/reset", reset).AssertRedirectBackWithErrors("email")
}

func TestAnUnknownEmailGetsTheSameAnswerAndNoMail(t *testing.T) {
	client := tests.New(t)
	sent := mailtest.New(client)

	client.From("/admin/forgot-password").
		PostJSON("/admin/forgot-password/forms/forgot", map[string]any{"email": "nobody@example.com"}).
		AssertRedirect("/admin/forgot-password")
	if n := len(sent.Queued[auth.ResetPasswordEmail]()); n != 0 {
		t.Fatalf("queued %d reset mails", n)
	}
	client.From("/admin/reset-password/abc").
		PostJSON("/admin/reset-password/abc/forms/reset", map[string]any{"email": "nobody@example.com", "password": "new-password", "password_confirmation": "new-password"}).
		AssertRedirectBackWithErrors("email")
}

func TestTheProfileIsInTheUserMenuAndSavesTheName(t *testing.T) {
	client := tests.New(t)
	client.Seed("database")
	admin := seededAdmin(t, client)

	client.ActingAs(&admin).Get("/admin/profile").
		AssertOK().
		AssertProp("title", "Profile").
		AssertProp("tbtop.userMenuItems.0.href", "/admin/profile")
	client.ActingAs(&admin).From("/admin/profile").
		PostJSON("/admin/profile/forms/profile", map[string]any{"name": "Root", "email": "admin@admin.com"}).
		AssertRedirectBackWithoutErrors()
	client.AssertDatabaseHas("users", db.Values{"email": "admin@admin.com", "name": "Root"})
}

func TestANewEmailNeedsTheCurrentPasswordAndIsVerifiedAgain(t *testing.T) {
	client := tests.New(t)
	client.Seed("database")
	sent := mailtest.New(client)
	signIn(client, "admin@admin.com", "password")

	profile := map[string]any{"name": "Admin", "email": "root@admin.com", "current_password": ""}
	client.From("/admin/profile").PostJSON("/admin/profile/forms/profile", profile).AssertRedirectBackWithErrors("current_password")
	profile["current_password"] = "wrong"
	client.From("/admin/profile").PostJSON("/admin/profile/forms/profile", profile).AssertRedirectBackWithErrors("current_password")
	profile["email"] = "Root@admin.com"
	client.From("/admin/profile").PostJSON("/admin/profile/forms/profile", profile).AssertRedirectBackWithErrors("email")
	profile["email"], profile["current_password"] = "root@admin.com", "password"
	client.From("/admin/profile").PostJSON("/admin/profile/forms/profile", profile).AssertRedirectBackWithoutErrors()

	client.AssertDatabaseHas("users", db.Values{"email": "root@admin.com", "email_verified_at": nil})
	sent.AssertQueued(func(_ auth.VerificationEmail, email mail.QueuedEmail) bool { return email.HasTo("root@admin.com") })
	client.Get("/admin/posts").AssertRedirect("/admin/verify-email")
}

func TestThePasswordChangeKeepsThisSession(t *testing.T) {
	client := tests.New(t)
	client.Seed("database")
	signIn(client, "admin@admin.com", "password")

	change := map[string]any{"current_password": "password", "password": "short", "password_confirmation": "short"}
	client.From("/admin/profile").PostJSON("/admin/profile/forms/password", change).AssertRedirectBackWithErrors("password")
	change["password"], change["password_confirmation"] = "new-password", "new-password"
	client.From("/admin/profile").PostJSON("/admin/profile/forms/password", change).AssertRedirectBackWithoutErrors()

	client.Get("/admin").AssertOK()
	hashed, err := db.Table("users").WhereEq("email", "admin@admin.com").Value[string](client.Context(), "password")
	if err != nil || !hash.Check("new-password", hashed) {
		t.Fatalf("password not changed (%v)", err)
	}
}

func TestAnUnverifiedUserVerifiesThroughTheSignedLink(t *testing.T) {
	client := tests.New(t)
	client.Seed("database")
	sent := mailtest.New(client)
	if _, err := db.Table("users").WhereEq("email", "admin@admin.com").Update(client.Context(), db.Values{"email_verified_at": nil}); err != nil {
		t.Fatal(err)
	}
	signIn(client, "admin@admin.com", "password")

	client.Get("/admin/posts").AssertRedirect("/admin/verify-email")
	client.WithHeader("Accept", "application/json").Get("/admin/posts/tables/posts").AssertForbidden()
	client.Get("/admin/verify-email").AssertOK().AssertProp("title", "Verify your email")
	client.Get("/admin/profile").AssertOK()

	client.PostJSON("/admin/verify-email/actions/send", map[string]any{"payload": map[string]any{}}).AssertOK()
	queued := sent.Queued[auth.VerificationEmail]()
	if len(queued) != 1 {
		t.Fatalf("queued %d verification mails", len(queued))
	}
	link, _ := url.Parse(queued[0].Mailable.URL)
	client.Get(link.Path + "?expires=1&signature=forged").AssertForbidden()
	client.Get(link.RequestURI()).AssertRedirect("/admin/posts")

	client.Get("/admin/posts").AssertOK()
	client.AssertDatabaseMissing("users", db.Values{"email": "admin@admin.com", "email_verified_at": nil})
}

func TestTwoFactorEnrolsChallengesAndTurnsOff(t *testing.T) {
	client := tests.New(t)
	client.Seed("database")
	signIn(client, "admin@admin.com", "password")

	// Off: the current password starts enrolment, the first code confirms it.
	client.Get("/admin/profile").AssertOK()
	client.From("/admin/profile").
		PostJSON("/admin/profile/forms/two_factor_enable", map[string]any{"current_password": "password"}).
		AssertRedirectBackWithoutErrors()
	secret := pendingSecret(t, client)
	client.From("/admin/profile").
		PostJSON("/admin/profile/forms/two_factor_confirm", map[string]any{"code": "000000"}).
		AssertRedirectBackWithErrors("code")
	client.From("/admin/profile").
		PostJSON("/admin/profile/forms/two_factor_confirm", map[string]any{"code": code(client, secret, 0)}).
		AssertRedirectBackWithoutErrors()
	client.Get("/admin/profile").AssertOK()
	// The enrolling session passed: the panel does not challenge it.
	client.Get("/admin/posts").AssertOK()

	// A new sign-in parks the user until the code.
	client.Post("/admin/logout", nil).AssertGuest()
	client.Get("/admin/two-factor-challenge").AssertRedirect("/admin/login")
	client.From("/admin/login").
		PostJSON("/admin/login/forms/login", map[string]any{"email": "admin@admin.com", "password": "password"}).
		AssertRedirect("/admin/two-factor-challenge").
		AssertGuest()
	client.Get("/admin/two-factor-challenge").AssertOK().AssertProp("title", "Two-factor authentication")
	// The confirming code's step is spent; the next one passes.
	client.From("/admin/two-factor-challenge").
		PostJSON("/admin/two-factor-challenge/forms/challenge", map[string]any{"code": code(client, secret, 0)}).
		AssertRedirectBackWithErrors("code")
	client.From("/admin/two-factor-challenge").
		PostJSON("/admin/two-factor-challenge/forms/challenge", map[string]any{"code": code(client, secret, 1)}).
		AssertRedirect("/admin").
		AssertAuthenticated()

	// Off takes a code too.
	client.Travel(60_000_000_000)
	disable := map[string]any{"payload": map[string]any{"form": map[string]any{"code": "000000"}}}
	client.PostJSON("/admin/profile/actions/disable", disable).AssertUnprocessable()
	disable["payload"].(map[string]any)["form"] = map[string]any{"code": code(client, secret, 0)}
	client.PostJSON("/admin/profile/actions/disable", disable).AssertOK()
	client.AssertDatabaseHas("users", db.Values{"email": "admin@admin.com", "two_factor_confirmed_at": nil, "two_factor_secret": nil})
}

func TestARecoveryCodeSignsInOnce(t *testing.T) {
	client := tests.New(t)
	client.Seed("database")
	signIn(client, "admin@admin.com", "password")
	client.From("/admin/profile").PostJSON("/admin/profile/forms/two_factor_enable", map[string]any{"current_password": "password"})
	secret := pendingSecret(t, client)
	client.From("/admin/profile").PostJSON("/admin/profile/forms/two_factor_confirm", map[string]any{"code": code(client, secret, 0)}).AssertRedirectBackWithoutErrors()
	recovery := recoveryCodes(t, client)
	if len(recovery) != 8 {
		t.Fatalf("%d recovery codes", len(recovery))
	}

	for range 2 {
		client.Post("/admin/logout", nil)
		signIn(client, "admin@admin.com", "password")
		client.From("/admin/two-factor-challenge").PostJSON("/admin/two-factor-challenge/forms/challenge", map[string]any{"code": recovery[0]})
	}
	client.Get("/admin/posts").AssertRedirect("/admin/login")
	if left := recoveryCodes(t, client); len(left) != 7 {
		t.Fatalf("%d recovery codes left", len(left))
	}
}

func TestASessionWithoutThePassIsSentToTheChallenge(t *testing.T) {
	client := tests.New(t)
	client.Seed("database")
	admin := seededAdmin(t, client)
	enableTwoFactor(t, client)

	client.ActingAs(&admin).Get("/admin/posts").AssertRedirect("/admin/two-factor-challenge")
	client.ActingAs(&admin).WithHeader("Accept", "application/json").Get("/admin/posts/tables/posts").AssertForbidden()
	client.ActingAs(&admin).Post("/admin/logout", nil).AssertRedirect("/admin/login")
}

func TestTheChallengeLocksOutAfterFiveWrongCodes(t *testing.T) {
	client := tests.New(t)
	client.Seed("database")
	enableTwoFactor(t, client)
	signIn(client, "admin@admin.com", "password")

	for range 5 {
		client.From("/admin/two-factor-challenge").PostJSON("/admin/two-factor-challenge/forms/challenge", map[string]any{"code": "000000"})
	}
	// The lockout drops the parked sign-in: the password is needed again.
	client.Get("/admin/two-factor-challenge").AssertRedirect("/admin/login")
}

func enableTwoFactor(t *testing.T, client *laraveltest.Client) {
	t.Helper()
	secret, err := crypt.EncryptString(client.Context(), "JBSWY3DPEHPK3PXP")
	if err != nil {
		t.Fatal(err)
	}
	if _, err := db.Table("users").WhereEq("email", "admin@admin.com").Update(client.Context(), db.Values{
		"two_factor_secret": secret, "two_factor_confirmed_at": client.Now(),
	}); err != nil {
		t.Fatal(err)
	}
}

func pendingSecret(t *testing.T, client *laraveltest.Client) string {
	t.Helper()
	stored, err := db.Table("users").WhereEq("email", "admin@admin.com").Value[string](client.Context(), "two_factor_secret")
	if err != nil {
		t.Fatal(err)
	}
	secret, err := crypt.DecryptString(client.Context(), stored)
	if err != nil {
		t.Fatal(err)
	}

	return secret
}

func recoveryCodes(t *testing.T, client *laraveltest.Client) []string {
	t.Helper()
	stored, err := db.Table("users").WhereEq("email", "admin@admin.com").Value[string](client.Context(), "two_factor_recovery_codes")
	if err != nil {
		t.Fatal(err)
	}
	codes, err := crypt.Decrypt[[]string](client.Context(), stored)
	if err != nil {
		t.Fatal(err)
	}

	return codes
}

// code is the authenticator app's code for secret, steps 30-second steps
// after the client's now (RFC 6238, SHA1, six digits).
func code(client *laraveltest.Client, secret string, steps int64) string {
	key, _ := base32.StdEncoding.WithPadding(base32.NoPadding).DecodeString(secret)
	var counter [8]byte
	binary.BigEndian.PutUint64(counter[:], uint64(client.Now().Unix()/30+steps))
	mac := hmac.New(sha1.New, key)
	mac.Write(counter[:])
	sum := mac.Sum(nil)
	offset := sum[len(sum)-1] & 0x0f

	return fmt.Sprintf("%06d", (binary.BigEndian.Uint32(sum[offset:offset+4])&0x7fffffff)%1_000_000)
}
