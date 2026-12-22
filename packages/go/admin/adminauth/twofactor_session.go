package adminauth

import (
	"crypto/hmac"
	"time"

	"go.laravel.com/auth"
	"go.laravel.com/date"
	"go.laravel.com/web"
)

const (
	pendingKey = "tbtop_two_factor.pending"
	passedKey  = "tbtop_two_factor.passed"
	// parkedFor is how long a parked sign-in waits for its code.
	parkedFor = 10 * time.Minute
)

// parked is a password-checked user the session holds, not yet signed in,
// until the challenge passes.
type parked struct {
	Panel    string `json:"panel"`
	ID       string `json:"id"`
	Remember bool   `json:"remember"`
	At       int64  `json:"at"`
	// Hash is a digest of the password hash, so a reset elsewhere ends the
	// parked sign-in, and the session never holds the hash itself.
	Hash string `json:"hash"`
}

// twoFactorSession is what the session knows about the panel's second
// factor: the parked sign-in, and which user passed the challenge. The pass
// names the user, so it never covers another account, and a session a
// remember cookie restored has none.
type twoFactorSession[U auth.Authenticatable] struct {
	a *Auth[U]
	r *web.Request
}

func (a *Auth[U]) twoFactorSession(r *web.Request) twoFactorSession[U] {
	return twoFactorSession[U]{a: a, r: r}
}

func (t twoFactorSession[U]) park(user *U, remember bool) {
	digest, _ := sign(t.r, (*user).AuthPassword())
	t.r.Session().Put(pendingKey, parked{
		Panel: t.a.id(), ID: (*user).AuthIdentifier(), Remember: remember,
		At: date.Now(t.r).Unix(), Hash: digest,
	})
}

// parkedUser is the parked user while the sign-in is under ten minutes old
// and their password has not changed since.
func (t twoFactorSession[U]) parkedUser() (*U, error) {
	if !t.r.HasSession() {
		return nil, nil
	}
	p, ok := t.r.Session().Value[parked](pendingKey)
	if !ok || p.Panel != t.a.id() || date.Now(t.r).Sub(time.Unix(p.At, 0)) > parkedFor {
		return nil, nil
	}
	user, err := t.a.Users.Find(t.r, p.ID)
	if err != nil || user == nil {
		return nil, err
	}
	digest, err := sign(t.r, (*user).AuthPassword())
	if err != nil || !hmac.Equal([]byte(digest), []byte(p.Hash)) {
		return nil, err
	}

	return user, nil
}

// challengedUser is who owes a code: the parked user, else a signed-in user
// with a second factor who has not passed it in this session.
func (t twoFactorSession[U]) challengedUser() (*U, error) {
	user, err := t.parkedUser()
	if err != nil {
		return nil, err
	}
	if user == nil {
		user = t.a.user(t.r)
	}
	if user == nil || t.hasPassed(user) {
		return nil, nil
	}
	enabled, err := t.a.factors().enabled(t.r, user)
	if err != nil || !enabled {
		return nil, err
	}

	return user, nil
}

func (t twoFactorSession[U]) remembers() bool {
	p, _ := t.r.Session().Value[parked](pendingKey)

	return p.Remember
}

func (t twoFactorSession[U]) forgetParked() {
	if t.r.HasSession() {
		t.r.Session().Forget(pendingKey)
	}
}

func (t twoFactorSession[U]) pass(user *U) {
	t.r.Session().Put(t.passKey(), identity(user))
}

func (t twoFactorSession[U]) hasPassed(user *U) bool {
	if !t.r.HasSession() {
		return false
	}
	passed, _ := t.r.Session().Value[string](t.passKey())

	return passed == identity(user)
}

func (t twoFactorSession[U]) passKey() string { return passedKey + "." + t.a.id() }
