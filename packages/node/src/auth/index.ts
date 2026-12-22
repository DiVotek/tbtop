import type { SessionStore } from "../server/inertia/session";
import type { PageDef } from "../server/page";
import type { AuthConfig, AuthUserRow } from "./config";
import { authGate } from "./gates";
import { loginPage } from "./pages/login";
import { passwordResetPages } from "./pages/passwordReset";
import { profilePage } from "./pages/profile";
import { twoFactorChallengePage } from "./pages/twoFactorChallenge";
import { verifyEmailPage } from "./pages/verifyEmail";
import { authRoute } from "./routes";
import { AuthRuntime, type PanelRef } from "./runtime";
import { authSettings } from "./settings";
import { t } from "./strings";

export type { AuthConfig, AuthUserRow } from "./config";

/** What the panel needs of its auth: the pages, the gate, the extra route. */
export interface PanelAuth {
	runtime: AuthRuntime;
	pages: PageDef[];
	loginPath: string;
	profileLink: { label: () => string; url: string; icon: string } | null;
}

function pagesOf(runtime: AuthRuntime): PageDef[] {
	const { reset, verify, twoFactor, profile } = runtime.settings;
	return [
		loginPage(runtime),
		...(reset === null ? [] : passwordResetPages(runtime, reset)),
		...(twoFactor === null ? [] : [twoFactorChallengePage(runtime, twoFactor.path)]),
		...(verify === null ? [] : [verifyEmailPage(runtime, verify)]),
		...(profile === null ? [] : [profilePage(runtime, profile.path)]),
	];
}

/** The package's auth pages for one panel (PHP: `admin:install --auth --2fa`). */
export function panelAuth<U extends AuthUserRow>(
	config: AuthConfig<U>,
	panel: PanelRef,
	sessions: (request: Request) => Promise<SessionStore>,
): PanelAuth {
	const settings = authSettings(config as unknown as AuthConfig);
	const runtime = new AuthRuntime(settings, panel, sessions);
	const profile = settings.profile;
	return {
		runtime,
		pages: pagesOf(runtime),
		loginPath: runtime.url(settings.login.path),
		profileLink:
			profile === null
				? null
				: {
						label: () => t("auth.profile.title"),
						url: runtime.url(profile.path),
						icon: "user",
					},
	};
}

/** Throws when a host page sits on an auth page's path: the first match would win silently. */
export function assertNoAuthCollision(auth: PanelAuth, pages: PageDef[]): void {
	const taken = new Set(auth.pages.map((page) => page.path));
	const clash = pages.find((page) => taken.has(page.path));
	if (clash !== undefined) {
		throw new Error(
			`Page "${clash.path}" collides with an auth page; set the auth page's own path.`,
		);
	}
}

export { authGate, authRoute };
