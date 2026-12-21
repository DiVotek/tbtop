import { type ActionCtx, Effects, type FormBuilder, type S } from "../../dsl";
import { definePage, type PageDef } from "../../server/page";
import type { AuthUserRow } from "../config";
import { check, confirmCurrentPassword, fail, signedIn, withRole } from "../flow";
import type { AuthRuntime } from "../runtime";
import { t } from "../strings";
import { twoFactorForms } from "./profileTwoFactor";
import { needsVerification, sendVerificationLink } from "./verifyEmail";

export interface ProfileCore {
	profileForm(s: S): Promise<FormBuilder>;
	passwordForm(s: S): FormBuilder;
	/** Empty while two-factor sign-in is off. */
	twoFactorForms(s: S): Promise<FormBuilder[]>;
	updateProfile(ctx: ActionCtx): Promise<Effects>;
	updatePassword(ctx: ActionCtx): Promise<Effects>;
}

/**
 * A new email is lowercase (as Breeze) and unique among users; a stored mixed-case one
 * still saves the name. Uniqueness is checked only after the current password, so the
 * form can't probe which addresses have an account.
 */
async function profileInput(auth: AuthRuntime, row: AuthUserRow, ctx: ActionCtx) {
	const changed = ctx.form.email !== row.email;
	const email = ["required", "string", ...(changed ? ["lowercase"] : []), "email", "max:255"];
	const form = await check(ctx.form, { name: ["required", "string", "max:255"], email });
	if (changed) {
		await confirmCurrentPassword(auth, row, ctx.form.current_password);
		const owner = await auth.users.findByEmail(String(form.email));
		if (owner !== null && String(owner.id) !== String(row.id)) {
			throw fail("email", t("auth.profile.email_taken"));
		}
	}
	return { name: String(form.name), email: String(form.email), changed };
}

/**
 * A new email needs the current password: resets go to that address. A
 * changed email is unverified again and gets a link while verification is on.
 */
async function updateProfile(auth: AuthRuntime, ctx: ActionCtx): Promise<Effects> {
	const row = await signedIn(auth, ctx.request);
	const { name, email, changed } = await profileInput(auth, row, ctx);
	const reverify = changed && needsVerification(auth, { ...row, email_verified_at: null });
	const patch = { name, email, ...(reverify ? { email_verified_at: null } : {}) };
	await auth.users.update(row.id, patch);
	const effects = Effects.make().notify(t("auth.profile.saved")).resetForm("profile");
	if (reverify) {
		await sendVerificationLink(auth, { ...row, ...patch });
		effects.notify(t("auth.verify.sent"));
	}
	return effects;
}

/** The new digest is stored for this session only, so every other session is signed out. */
async function updatePassword(auth: AuthRuntime, ctx: ActionCtx): Promise<Effects> {
	const row = await signedIn(auth, ctx.request);
	const rules = ["required", "string", "confirmed", ...auth.settings.passwordRules];
	const form = await check(ctx.form, { password: rules });
	await confirmCurrentPassword(auth, row, ctx.form.current_password);
	const password = await auth.settings.config.passwords.hash(String(form.password));
	await auth.users.update(row.id, { password });
	await auth.keepSignedIn(ctx.request, { ...row, password });
	return Effects.make().notify(t("auth.profile.changed")).resetForm("password");
}

interface Parts {
	auth: AuthRuntime;
	core: ProfileCore;
	request: Request;
}

const card = (s: S, title: string, children: unknown[]) =>
	s.section({ title, variant: "card" }, children);

async function profileForm(s: S, { auth, core, request }: Parts): Promise<FormBuilder> {
	const row = await signedIn(auth, request);
	return s
		.form("profile", [
			card(s, t("auth.profile.details"), [
				s.text("name").label(t("auth.profile.name")).required(),
				s.text("email").label(t("auth.login.email")).required().rules("email"),
				s
					.password("current_password")
					.label(t("auth.profile.current"))
					.helperText(t("auth.profile.current_for_email")),
				s.actionsRow([
					s.action("save").label(t("auth.profile.save")).color("primary").submit(),
				]),
			]),
		])
		.record({ name: String(row.name ?? ""), email: row.email, current_password: "" })
		.onSubmit((ctx) => core.updateProfile(ctx));
}

function passwordForm(s: S, core: ProfileCore): FormBuilder {
	return s
		.form("password", [
			card(s, t("auth.profile.password"), [
				s.password("current_password").label(t("auth.profile.current")).required(),
				s.password("password").label(t("auth.reset.password")).required(),
				s.password("password_confirmation").label(t("auth.reset.confirm")).required(),
				s.actionsRow([
					s.action("change").label(t("auth.profile.change")).color("primary").submit(),
				]),
			]),
		])
		.guardUnsaved(false)
		.record({ current_password: "", password: "", password_confirmation: "" })
		.onSubmit((ctx) => core.updatePassword(ctx));
}

function profileCore(auth: AuthRuntime, request: Request): ProfileCore {
	const core: ProfileCore = {
		profileForm: (s) => profileForm(s, { auth, core, request }),
		passwordForm: (s) => passwordForm(s, core),
		twoFactorForms: (s) => twoFactorForms(s, auth, request),
		updateProfile: (ctx) => updateProfile(auth, ctx),
		updatePassword: (ctx) => updatePassword(auth, ctx),
	};
	return core;
}

/** The signed-in user's own name, email, password and second factor, one section each. */
export function profilePage(auth: AuthRuntime, path: string): PageDef {
	const page = definePage({
		path,
		title: () => t("auth.profile.title"),
		mcp: false,
		view: async (s, { request }) => {
			const core = profileCore(auth, request);
			const custom = auth.settings.profile?.view?.(s, core);
			return (
				custom ??
				s.stack([
					await core.profileForm(s),
					core.passwordForm(s),
					...(await core.twoFactorForms(s)),
				])
			);
		},
	});
	return withRole(page, "profile");
}
