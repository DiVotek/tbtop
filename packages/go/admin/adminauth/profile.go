package adminauth

import (
	"reflect"
	"strings"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/auth"
	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/rate"
	"go.laravel.com/web"
)

// ProfileInput is the profile form's input.
type ProfileInput struct {
	Name            string `json:"name"`
	Email           string `json:"email"`
	CurrentPassword string `json:"current_password"`
}

// PasswordInput is the change-password form's input.
type PasswordInput struct {
	CurrentPassword      string `json:"current_password"`
	Password             string `json:"password"`
	PasswordConfirmation string `json:"password_confirmation"`
}

// profilePage is the signed-in user's own name, email and password, behind
// the panel's sign-in like any other page; two-factor last while TwoFactor.
func (a *Auth[U]) profilePage() *admin.Page {
	return &admin.Page{
		Path:        "profile",
		Name:        ProfilePage,
		TitleFn:     func(ctx *admin.PageCtx) string { return ctx.Trans("auth.profile.title") },
		HideFromMCP: true,
		View: func(s *admin.S, ctx *admin.PageCtx) (admin.Node, error) {
			user := a.user(ctx.Request)
			if user == nil {
				return nil, auth.ErrUnauthenticated
			}
			nodes := []admin.Node{a.profileForm(s, ctx, user), a.passwordForm(s, ctx)}
			if a.TwoFactor {
				form, err := a.twoFactorForm(s, ctx, user)
				if err != nil {
					return nil, err
				}
				nodes = append(nodes, form)
			}

			return s.Stack(nodes...), nil
		},
	}
}

func (a *Auth[U]) profileForm(s *admin.S, ctx *admin.PageCtx, user *U) admin.Node {
	return s.FormFor[ProfileInput]("profile",
		s.Section(
			s.Text("name").Label(ctx.Trans("auth.profile.name")).Required().Rules("string", "max:255"),
			s.Text("email").Label(ctx.Trans("auth.login.email")).Required().Rules("string", "email", "max:255"),
			s.Password("current_password").Label(ctx.Trans("auth.profile.current")).HelperText(ctx.Trans("auth.profile.current_for_email")),
			s.ActionsRow(s.Action("save").Label(ctx.Trans("auth.profile.save")).Color(admin.ColorPrimary).Submit()),
		).Title(ctx.Trans("auth.profile.details")).Variant("card"),
	).Record(ProfileInput{Name: stringField(user, "Name"), Email: stringField(user, "Email")}).OnSubmit(a.UpdateProfile)
}

func (a *Auth[U]) passwordForm(s *admin.S, ctx *admin.PageCtx) admin.Node {
	return s.FormFor[PasswordInput]("password",
		s.Section(
			s.Password("current_password").Label(ctx.Trans("auth.profile.current")).Required(),
			s.Password("password").Label(ctx.Trans("auth.reset.password")).Rules(a.passwordRules()...),
			s.Password("password_confirmation").Label(ctx.Trans("auth.reset.confirm")).Required(),
			s.ActionsRow(s.Action("change").Label(ctx.Trans("auth.profile.change")).Color(admin.ColorPrimary).Submit()),
		).Title(ctx.Trans("auth.profile.password")).Variant("card"),
	).GuardUnsaved(false).Record(PasswordInput{}).OnSubmit(a.UpdatePassword)
}

// UpdateProfile saves the name and the email. A new email needs the current
// password, or a hijacked session could redirect password resets; it must
// be lowercase and free, and a user who verifies emails is marked unverified
// and mailed a link to the new address.
func (a *Auth[U]) UpdateProfile(ctx *admin.ActionCtx, in ProfileInput) (admin.Outcome, error) {
	r := ctx.Request
	user := a.user(r)
	if user == nil {
		return nil, auth.ErrUnauthenticated
	}
	values := db.Values{"name": in.Name}
	changed := in.Email != stringField(user, "Email")
	if changed {
		if err := a.checkNewEmail(ctx, user, in.Email); err != nil {
			return nil, err
		}
		if err := a.confirmCurrentPassword(ctx, user, in.CurrentPassword); err != nil {
			return nil, err
		}
		values["email"] = in.Email
		if a.verifies() {
			values["email_verified_at"] = nil
		}
	}
	if _, ok := reflect.TypeFor[U]().FieldByName("UpdatedAt"); ok {
		values["updated_at"] = date.Now(r)
	}
	if _, err := userRow(user).Update(r, values); err != nil {
		return nil, err
	}
	effects := admin.NewEffects().Notify(ctx.Trans("auth.profile.saved")).ResetForm("profile")
	if changed && a.verifies() {
		fresh, err := a.Users.Find(r, (*user).AuthIdentifier())
		if err != nil {
			return nil, err
		}
		if fresh != nil {
			if err := a.sendVerification(r, fresh); err != nil {
				return nil, err
			}
			effects.Notify(ctx.Trans("auth.verify.sent"))
		}
	}

	return effects, nil
}

// checkNewEmail refuses a new email that is not lowercase or that another
// user has.
func (a *Auth[U]) checkNewEmail(ctx *admin.ActionCtx, user *U, email string) error {
	if email != strings.ToLower(email) {
		return fieldError("email", ctx.Trans("auth.profile.email_lowercase"))
	}
	taken, err := db.Table(userTable[U]()).WhereEq("email", email).Where("id", "!=", (*user).AuthIdentifier()).Exists(ctx.Request)
	if err != nil {
		return err
	}
	if taken {
		return fieldError("email", ctx.Trans("auth.profile.email_taken"))
	}

	return nil
}

// UpdatePassword changes the password once the current one matches. This
// session stays signed in; every other session and remember cookie ends.
func (a *Auth[U]) UpdatePassword(ctx *admin.ActionCtx, in PasswordInput) (admin.Outcome, error) {
	user := a.user(ctx.Request)
	if user == nil {
		return nil, auth.ErrUnauthenticated
	}
	if err := a.confirmCurrentPassword(ctx, user, in.CurrentPassword); err != nil {
		return nil, err
	}
	if err := auth.UpdatePassword(ctx.Request, in.Password); err != nil {
		return nil, err
	}

	return admin.NewEffects().Notify(ctx.Trans("auth.profile.changed")).ResetForm("password"), nil
}

// confirmCurrentPassword fails under current_password unless password is the
// signed-in user's; wrong ones are throttled per user, five a minute, across
// the profile's forms.
func (a *Auth[U]) confirmCurrentPassword(ctx *admin.ActionCtx, user *U, password string) error {
	r := ctx.Request
	key := "tbtop-profile-password|" + identity(user)
	limit := rate.PerMinute(5)
	if err := throttled(r, key, limit, "current_password", ctx.Trans("auth.profile.throttle")); err != nil {
		return err
	}
	if password == "" {
		return fieldError("current_password", ctx.Trans("auth.profile.current_required"))
	}
	if !auth.CheckPassword(r, password) {
		if err := rate.Hit(r, key, limit); err != nil {
			return err
		}

		return fieldError("current_password", ctx.Trans("auth.profile.wrong_password"))
	}

	return rate.Clear(r, key)
}

// signedIn is the user of a request to a page behind the panel's sign-in.
func (a *Auth[U]) signedIn(r *web.Request) (*U, error) {
	if user := a.user(r); user != nil {
		return user, nil
	}

	return nil, auth.ErrUnauthenticated
}
