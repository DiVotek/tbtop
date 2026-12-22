import { type ActionCtx, Effects, type FormBuilder, type S } from "../../dsl";
import { pull } from "../../server/inertia/session";
import type { AuthUserRow } from "../config";
import { confirmCurrentPassword, fail, signedIn } from "../flow";
import { type AuthRuntime, KEYS } from "../runtime";
import { choice, t } from "../strings";
import {
	isEnabled,
	isLockedOut,
	lockoutMessage,
	recoveryCodes,
	verifyCode,
} from "../twoFactor/codes";
import {
	confirmEnrollment,
	disableTwoFactor,
	pendingSecret,
	qrCode,
	regenerateRecoveryCodes,
	startEnrollment,
} from "../twoFactor/enrollment";
import { TwoFactorSession } from "../twoFactor/session";

interface Parts {
	auth: AuthRuntime;
	row: AuthUserRow;
	request: Request;
}

const card = (s: S, description: string, children: unknown[]) => [
	s.section({ title: t("auth.two_factor.title"), description, variant: "card" }, children),
];

const profileUrl = (auth: AuthRuntime) => auth.url(auth.settings.profile?.path ?? "profile");

/** New recovery codes go to the next render only, once. */
async function flashCodes(auth: AuthRuntime, request: Request, codes: string[]): Promise<void> {
	await (await auth.sessions(request)).set(KEYS.codes, codes);
}

async function enable(auth: AuthRuntime, ctx: ActionCtx): Promise<Effects> {
	const row = await signedIn(auth, ctx.request);
	await confirmCurrentPassword(auth, row, ctx.form.current_password);
	await startEnrollment(auth, row);
	return Effects.make();
}

/** The enrolling session has just shown the factor, so it counts as passed. */
async function confirm(auth: AuthRuntime, ctx: ActionCtx): Promise<Effects> {
	const row = await signedIn(auth, ctx.request);
	if (await isLockedOut(auth, row)) {
		throw fail("code", await lockoutMessage(auth, row));
	}
	const codes = await confirmEnrollment(auth, row, String(ctx.form.code ?? ""));
	if (codes === null) {
		throw fail("code", t("auth.two_factor.invalid"));
	}
	await (await TwoFactorSession.of(auth, ctx.request)).pass(row);
	await flashCodes(auth, ctx.request, codes);
	return Effects.make().notify(t("auth.two_factor.enabled"));
}

async function cancel(auth: AuthRuntime, ctx: ActionCtx): Promise<Effects> {
	const row = await signedIn(auth, ctx.request);
	if (!isEnabled(row)) {
		await disableTwoFactor(auth, row);
	}
	return Effects.make().redirect(profileUrl(auth));
}

/** The signed-in user, once the submitted code proves they still hold the factor. */
async function proven(auth: AuthRuntime, ctx: ActionCtx): Promise<AuthUserRow> {
	const row = await signedIn(auth, ctx.request);
	if (await isLockedOut(auth, row)) {
		throw fail("code", await lockoutMessage(auth, row));
	}
	if (!(await verifyCode(auth, row, String(ctx.form.code ?? "")))) {
		throw fail("code", t("auth.two_factor.invalid"));
	}
	return row;
}

async function regenerate(auth: AuthRuntime, ctx: ActionCtx): Promise<Effects> {
	const codes = await regenerateRecoveryCodes(auth, await proven(auth, ctx));
	await flashCodes(auth, ctx.request, codes);
	return Effects.make().notify(t("auth.two_factor.regenerated")).resetForm("two_factor_manage");
}

async function disable(auth: AuthRuntime, ctx: ActionCtx): Promise<Effects> {
	await disableTwoFactor(auth, await proven(auth, ctx));
	return Effects.make().notify(t("auth.two_factor.disabled")).redirect(profileUrl(auth));
}

function enableForm(s: S, auth: AuthRuntime): FormBuilder {
	return s
		.form(
			"two_factor_enable",
			card(s, t("auth.two_factor.off"), [
				s.password("current_password").label(t("auth.profile.current")).required(),
				s.actionsRow([
					s.action("enable").label(t("auth.two_factor.enable")).color("primary").submit(),
				]),
			]),
		)
		.guardUnsaved(false)
		.record({ current_password: "" })
		.onSubmit((ctx) => enable(auth, ctx));
}

function confirmForm(s: S, { auth, row }: Parts, secret: string): FormBuilder {
	const grouped = secret.replaceAll(/(.{4})/g, "$1 ").trim();
	return s
		.form(
			"two_factor_confirm",
			card(s, t("auth.two_factor.scan"), [
				s.displayImage(qrCode(auth, row, secret)).alt(t("auth.two_factor.qr_alt")),
				s.displayValue(grouped).copyable(t("auth.two_factor.copied")),
				s.otp("code").label(t("auth.two_factor.code")).length(6).required(),
				s.actionsRow([
					s
						.action("confirm")
						.label(t("auth.two_factor.confirm"))
						.color("primary")
						.submit(),
					s
						.action("cancel")
						.label(t("auth.two_factor.cancel"))
						.withoutValidation()
						.handle((ctx) => cancel(auth, ctx)),
				]),
			]),
		)
		.guardUnsaved(false)
		.record({ code: "" })
		.onSubmit((ctx) => confirm(auth, ctx));
}

async function manageForm(s: S, { auth, row, request }: Parts): Promise<FormBuilder> {
	const flashed = await pull(await auth.sessions(request), KEYS.codes);
	const count = (await recoveryCodes(auth, row)).length;
	const codes = Array.isArray(flashed)
		? [
				s.displayAlert(t("auth.two_factor.save_codes")).color("warning"),
				s
					.displayValue(flashed.join("\n"))
					.multiline()
					.copyable(t("auth.two_factor.copied")),
			]
		: [];
	return s
		.form(
			"two_factor_manage",
			card(s, choice("auth.two_factor.on", count), [
				...codes,
				s
					.text("code")
					.label(t("auth.two_factor.manage_code"))
					.required()
					.rules(["string", "max:64"]),
				s.actionsRow([
					s.action("regenerate").label(t("auth.two_factor.regenerate")).submit(),
					s
						.action("disable")
						.label(t("auth.two_factor.disable"))
						.color("danger")
						.confirm(t("auth.two_factor.disable_confirm"))
						.handle((ctx) => disable(auth, ctx)),
				]),
			]),
		)
		.guardUnsaved(false)
		.record({ code: "" })
		.onSubmit((ctx) => regenerate(auth, ctx));
}

/** The profile's two-factor section: off, pending (QR code and setup key) or on. */
export async function twoFactorForms(
	s: S,
	auth: AuthRuntime,
	request: Request,
): Promise<FormBuilder[]> {
	if (auth.settings.twoFactor === null) {
		return [];
	}
	const row = await signedIn(auth, request);
	if (isEnabled(row)) {
		return [await manageForm(s, { auth, row, request })];
	}
	const secret = await pendingSecret(auth, row);
	return [secret === null ? enableForm(s, auth) : confirmForm(s, { auth, row, request }, secret)];
}
