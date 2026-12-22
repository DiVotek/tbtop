package adminauth

import (
	"context"
	"crypto/subtle"
	"errors"
	"strings"
	"time"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/auth"
	"go.laravel.com/crypt"
	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/rate"
	"go.laravel.com/web"
)

// The user table's columns, Fortify's plus the replay marker, as in PHP.
const (
	colSecret    = "two_factor_secret"
	colCodes     = "two_factor_recovery_codes"
	colConfirmed = "two_factor_confirmed_at"
	colLastStep  = "two_factor_last_used_step"

	recoveryCodes = 8
	// maxCodeAttempts are the failed codes allowed per user per minute.
	maxCodeAttempts = 5
)

// errLockedOut marks a code refused because the user ran out of attempts.
var errLockedOut = errors.New("adminauth: too many two-factor codes")

// lockout is the throttle's answer on the code field; errors.Is finds
// errLockedOut in it.
type lockout struct{ input *web.InputError }

func (l lockout) Error() string        { return l.input.Error() }
func (l lockout) Unwrap() error        { return l.input }
func (l lockout) Is(target error) bool { return target == errLockedOut }

// factorRow is a user's second factor as the columns hold it: the secret and
// the recovery codes encrypted, the codes as a JSON list.
type factorRow struct {
	Secret      *string    `db:"two_factor_secret"`
	Codes       *string    `db:"two_factor_recovery_codes"`
	ConfirmedAt *time.Time `db:"two_factor_confirmed_at"`
	LastStep    *int64     `db:"two_factor_last_used_step"`
}

// factors reads and writes U's second factor in U's table, by its id column.
type factors[U auth.Authenticatable] struct{ a *Auth[U] }

func (a *Auth[U]) factors() factors[U] { return factors[U]{a: a} }

func (factors[U]) query(user *U) *db.Query { return userRow(user) }

func (f factors[U]) load(ctx context.Context, user *U) (factorRow, error) {
	return f.query(user).Select(colSecret, colCodes, colConfirmed, colLastStep).First[factorRow](ctx)
}

func (f factors[U]) save(ctx context.Context, user *U, values db.Values) error {
	_, err := f.query(user).Update(ctx, values)

	return err
}

// enabled reports a finished enrolment; a pending secret does not count.
func (f factors[U]) enabled(ctx context.Context, user *U) (bool, error) {
	row, err := f.load(ctx, user)

	return err == nil && row.ConfirmedAt != nil, err
}

// verify is nil for a TOTP of the user's secret newer than the last one
// accepted, or (with recovery) an unused recovery code, which it spends.
// Failures are throttled per user; a lockout wraps errLockedOut.
func (f factors[U]) verify(ctx *admin.ActionCtx, user *U, code string, recovery bool) error {
	r := ctx.Request
	key := "tbtop-two-factor|" + identity(user)
	limit := rate.PerMinute(maxCodeAttempts)
	if _, err := rate.Attempt(r, key, limit); err != nil {
		return f.lockout(ctx, err)
	}
	ok, err := f.acceptTOTP(r, user, code)
	if err == nil && !ok && recovery {
		ok, err = f.spendRecoveryCode(r, user, code)
	}
	if err != nil {
		return err
	}
	if ok {
		return rate.Clear(r, key)
	}
	if _, err := rate.Check(r, key, limit); err != nil {
		return f.lockout(ctx, err)
	}

	return fieldError("code", ctx.Trans("auth.two_factor.invalid"))
}

func (factors[U]) lockout(ctx *admin.ActionCtx, err error) error {
	if tooMany, ok := errors.AsType[*rate.TooManyAttemptsError](err); ok {
		return lockout{input: tooMany.On("code", ctx.Trans("auth.two_factor.throttle"))}
	}

	return err
}

// acceptTOTP checks a 6-digit code within one step of now, newer than the
// last accepted step, and records its step: a conditional update, so two
// requests with one code cannot both pass.
func (f factors[U]) acceptTOTP(ctx context.Context, user *U, code string) (bool, error) {
	code = strings.ReplaceAll(code, " ", "")
	row, err := f.load(ctx, user)
	if err != nil || row.Secret == nil || !sixDigits(code) {
		return false, err
	}
	secret, err := crypt.DecryptString(ctx, *row.Secret)
	if err != nil {
		return false, nil
	}
	now := date.Now(ctx).Unix() / totpPeriod
	for step := now - 1; step <= now+1; step++ {
		if row.LastStep != nil && step <= *row.LastStep {
			continue
		}
		if subtle.ConstantTimeCompare([]byte(totp(secret, step)), []byte(code)) != 1 {
			continue
		}
		n, err := f.query(user).
			WhereGroup(func(q *db.Query) *db.Query { return q.WhereNull(colLastStep).OrWhere(colLastStep, "<", step) }).
			Update(ctx, db.Values{colLastStep: step})

		return n == 1, err
	}

	return false, nil
}

// recoveryCodes are the unused recovery codes.
func (f factors[U]) recoveryCodes(ctx context.Context, row factorRow) []string {
	if row.Codes == nil {
		return nil
	}
	codes, err := crypt.Decrypt[[]string](ctx, *row.Codes)
	if err != nil {
		return nil
	}

	return codes
}

// spendRecoveryCode removes a matching code; the swap holds only if the list
// is still the one read, so one code cannot be redeemed twice at once.
func (f factors[U]) spendRecoveryCode(ctx context.Context, user *U, code string) (bool, error) {
	row, err := f.load(ctx, user)
	if err != nil || row.Codes == nil {
		return false, err
	}
	codes := f.recoveryCodes(ctx, row)
	code = strings.TrimSpace(code)
	for i, stored := range codes {
		if subtle.ConstantTimeCompare([]byte(stored), []byte(code)) != 1 {
			continue
		}
		rest, err := crypt.Encrypt(ctx, append(codes[:i:i], codes[i+1:]...))
		if err != nil {
			return false, err
		}
		n, err := f.query(user).WhereEq(colCodes, *row.Codes).Update(ctx, db.Values{colCodes: rest})

		return n == 1, err
	}

	return false, nil
}

// start stores a fresh unconfirmed secret; a factor already on stays.
func (f factors[U]) start(ctx context.Context, user *U) error {
	if on, err := f.enabled(ctx, user); err != nil || on {
		return err
	}
	secret, err := crypt.EncryptString(ctx, newSecret())
	if err != nil {
		return err
	}
	// A new secret starts a fresh replay marker.
	return f.save(ctx, user, db.Values{colSecret: secret, colCodes: nil, colConfirmed: nil, colLastStep: nil})
}

// pendingSecret is the unconfirmed secret, "" before enrolment or after it.
func (f factors[U]) pendingSecret(ctx context.Context, row factorRow) string {
	if row.ConfirmedAt != nil || row.Secret == nil {
		return ""
	}
	secret, err := crypt.DecryptString(ctx, *row.Secret)
	if err != nil {
		return ""
	}

	return secret
}

// confirm turns the factor on when code matches the pending secret, and
// returns the recovery codes it issued.
func (f factors[U]) confirm(ctx *admin.ActionCtx, user *U, code string) ([]string, error) {
	row, err := f.load(ctx.Request, user)
	if err != nil {
		return nil, err
	}
	if f.pendingSecret(ctx.Request, row) == "" {
		return nil, fieldError("code", ctx.Trans("auth.two_factor.invalid"))
	}
	if err := f.verify(ctx, user, code, false); err != nil {
		return nil, err
	}
	codes, stored, err := newRecoveryCodes(ctx.Request)
	if err != nil {
		return nil, err
	}

	return codes, f.save(ctx.Request, user, db.Values{colConfirmed: date.Now(ctx.Request), colCodes: stored})
}

func (f factors[U]) regenerate(ctx context.Context, user *U) ([]string, error) {
	codes, stored, err := newRecoveryCodes(ctx)
	if err != nil {
		return nil, err
	}

	return codes, f.save(ctx, user, db.Values{colCodes: stored})
}

// disable drops the secret and the codes, confirmed or still pending.
func (f factors[U]) disable(ctx context.Context, user *U) error {
	return f.save(ctx, user, db.Values{colSecret: nil, colCodes: nil, colConfirmed: nil, colLastStep: nil})
}

// newRecoveryCodes are Fortify's shape, two random halves of ten
// characters, and their encrypted JSON.
func newRecoveryCodes(ctx context.Context) ([]string, string, error) {
	codes := make([]string, recoveryCodes)
	for i := range codes {
		codes[i] = randomString(10) + "-" + randomString(10)
	}
	stored, err := crypt.Encrypt(ctx, codes)

	return codes, stored, err
}

func sixDigits(code string) bool {
	if len(code) != totpDigits {
		return false
	}
	for _, c := range code {
		if c < '0' || c > '9' {
			return false
		}
	}

	return true
}
