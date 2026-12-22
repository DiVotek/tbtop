package adminauth

import (
	"strconv"
	"strings"

	"github.com/DiVotek/tbtop/packages/go/admin"
)

// flashedCodes carries new recovery codes to the next render, once.
const flashedCodes = "tbtop_two_factor.recovery_codes"

// TwoFactorPasswordInput is the form that starts enrolment.
type TwoFactorPasswordInput struct {
	CurrentPassword string `json:"current_password"`
}

// TwoFactorCodeInput is a form that takes one code.
type TwoFactorCodeInput struct {
	Code string `json:"code"`
}

// twoFactorForm is the profile's two-factor section. Off: the current
// password starts enrolment. Pending: the QR code and setup key, confirmed by
// the first code. On: new recovery codes or turning it off, each with a code.
func (a *Auth[U]) twoFactorForm(s *admin.S, ctx *admin.PageCtx, user *U) (admin.Node, error) {
	f := a.factors()
	row, err := f.load(ctx.Request, user)
	if err != nil {
		return nil, err
	}
	if row.ConfirmedAt != nil {
		return a.twoFactorManageForm(s, ctx, len(f.recoveryCodes(ctx.Request, row))), nil
	}
	if secret := f.pendingSecret(ctx.Request, row); secret != "" {
		return a.twoFactorConfirmForm(s, ctx, user, secret)
	}

	return s.FormFor[TwoFactorPasswordInput]("two_factor_enable", a.twoFactorCard(s, ctx, ctx.Trans("auth.two_factor.off"),
		s.Password("current_password").Label(ctx.Trans("auth.profile.current")).Required(),
		s.ActionsRow(s.Action("enable").Label(ctx.Trans("auth.two_factor.enable")).Color(admin.ColorPrimary).Submit()),
	)).GuardUnsaved(false).Record(TwoFactorPasswordInput{}).OnSubmit(a.startTwoFactor), nil
}

func (a *Auth[U]) twoFactorConfirmForm(s *admin.S, ctx *admin.PageCtx, user *U, secret string) (admin.Node, error) {
	account := stringField(user, "Email")
	if account == "" {
		account = (*user).AuthIdentifier()
	}
	issuer := a.Issuer
	if issuer == "" {
		issuer = a.panel.Brand
	}
	image, err := qrCode(otpauthURL(issuer, account, secret))
	if err != nil {
		return nil, err
	}

	return s.FormFor[TwoFactorCodeInput]("two_factor_confirm", a.twoFactorCard(s, ctx, ctx.Trans("auth.two_factor.scan"),
		s.DisplayImage(image).Alt(ctx.Trans("auth.two_factor.qr_alt")),
		s.DisplayValue(chunked(secret)).Copyable(ctx.Trans("auth.two_factor.copied")),
		s.Otp("code").Label(ctx.Trans("auth.two_factor.code")).Length(6).Required(),
		s.ActionsRow(
			s.Action("confirm").Label(ctx.Trans("auth.two_factor.confirm")).Color(admin.ColorPrimary).Submit(),
			s.Action("cancel").Label(ctx.Trans("auth.two_factor.cancel")).WithoutValidation().Handle(a.cancelTwoFactor),
		),
	)).GuardUnsaved(false).Record(TwoFactorCodeInput{}).OnSubmit(a.confirmTwoFactor), nil
}

func (a *Auth[U]) twoFactorManageForm(s *admin.S, ctx *admin.PageCtx, left int) admin.Node {
	var children []admin.Node
	if codes, ok := ctx.Request.Session().Value[[]string](flashedCodes); ok && len(codes) > 0 {
		children = append(children,
			s.DisplayAlert(ctx.Trans("auth.two_factor.save_codes")).Color(admin.ColorWarning),
			s.DisplayValue(strings.Join(codes, "\n")).Multiline().Copyable(ctx.Trans("auth.two_factor.copied")),
		)
	}
	children = append(children,
		s.Text("code").Label(ctx.Trans("auth.two_factor.manage_code")).Required().Rules("string", "max:64"),
		s.ActionsRow(
			s.Action("regenerate").Label(ctx.Trans("auth.two_factor.regenerate")).Submit(),
			s.Action("disable").Label(ctx.Trans("auth.two_factor.disable")).Color(admin.ColorDanger).
				Confirm(ctx.Trans("auth.two_factor.disable_confirm")).Handle(a.disableTwoFactor, admin.NeedForm),
		),
	)
	description := choice(ctx.Trans("auth.two_factor.on", "count", strconv.Itoa(left)), left)

	return s.FormFor[TwoFactorCodeInput]("two_factor_manage", a.twoFactorCard(s, ctx, description, children...)).
		GuardUnsaved(false).Record(TwoFactorCodeInput{}).OnSubmit(a.regenerateRecoveryCodes)
}

func (a *Auth[U]) twoFactorCard(s *admin.S, ctx *admin.PageCtx, description string, children ...admin.Node) admin.Node {
	return s.Section(children...).Title(ctx.Trans("auth.two_factor.title")).Description(description).Variant("card")
}

func (a *Auth[U]) startTwoFactor(ctx *admin.ActionCtx, in TwoFactorPasswordInput) (admin.Outcome, error) {
	user, err := a.signedIn(ctx.Request)
	if err != nil {
		return nil, err
	}
	if err := a.confirmCurrentPassword(ctx, user, in.CurrentPassword); err != nil {
		return nil, err
	}

	return admin.NewEffects(), a.factors().start(ctx.Request, user)
}

// confirmTwoFactor turns the factor on. The enrolling session has just shown
// the factor, so it counts as passed and is not challenged straight away.
func (a *Auth[U]) confirmTwoFactor(ctx *admin.ActionCtx, in TwoFactorCodeInput) (admin.Outcome, error) {
	user, err := a.signedIn(ctx.Request)
	if err != nil {
		return nil, err
	}
	codes, err := a.factors().confirm(ctx, user, in.Code)
	if err != nil {
		return nil, err
	}
	a.twoFactorSession(ctx.Request).pass(user)
	ctx.Request.Session().Flash(flashedCodes, codes)

	return admin.NewEffects().Notify(ctx.Trans("auth.two_factor.enabled")), nil
}

func (a *Auth[U]) cancelTwoFactor(ctx *admin.ActionCtx) (admin.Outcome, error) {
	user, err := a.signedIn(ctx.Request)
	if err != nil {
		return nil, err
	}
	f := a.factors()
	if on, err := f.enabled(ctx.Request, user); err != nil || !on {
		if err == nil {
			err = f.disable(ctx.Request, user)
		}
		if err != nil {
			return nil, err
		}
	}

	return admin.NewEffects().Redirect(a.url("profile")), nil
}

func (a *Auth[U]) regenerateRecoveryCodes(ctx *admin.ActionCtx, in TwoFactorCodeInput) (admin.Outcome, error) {
	user, err := a.provenUser(ctx, in.Code)
	if err != nil {
		return nil, err
	}
	codes, err := a.factors().regenerate(ctx.Request, user)
	if err != nil {
		return nil, err
	}
	ctx.Request.Session().Flash(flashedCodes, codes)

	return admin.NewEffects().Notify(ctx.Trans("auth.two_factor.regenerated")).ResetForm("two_factor_manage"), nil
}

func (a *Auth[U]) disableTwoFactor(ctx *admin.ActionCtx) (admin.Outcome, error) {
	code, _ := ctx.Form["code"].(string)
	user, err := a.provenUser(ctx, code)
	if err != nil {
		return nil, err
	}
	if err := a.factors().disable(ctx.Request, user); err != nil {
		return nil, err
	}

	return admin.NewEffects().Notify(ctx.Trans("auth.two_factor.disabled")).Redirect(a.url("profile")), nil
}

// provenUser is the signed-in user once code proves they still hold the factor.
func (a *Auth[U]) provenUser(ctx *admin.ActionCtx, code string) (*U, error) {
	user, err := a.signedIn(ctx.Request)
	if err != nil {
		return nil, err
	}

	return user, a.factors().verify(ctx, user, code, true)
}

// choice picks the singular or plural half of "one|many", as trans_choice.
func choice(text string, count int) string {
	one, many, ok := strings.Cut(text, "|")
	if !ok {
		return text
	}
	if count == 1 {
		return one
	}

	return many
}
