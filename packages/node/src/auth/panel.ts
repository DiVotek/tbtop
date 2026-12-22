import type { AdminConfig } from "../server/config";
import type { SessionStore } from "../server/inertia/session";
import { assertNoAuthCollision, type PanelAuth, panelAuth } from ".";

/** The panel's auth from `createAdmin({ auth })`; null without one. */
export function withAuth(
	config: AdminConfig,
	panel: { id: string; prefix: string },
	sessions: (request: Request) => Promise<SessionStore>,
): PanelAuth | null {
	if (config.auth === undefined) {
		return null;
	}
	if (config.user !== undefined || config.loginPath !== undefined) {
		throw new Error(
			"createAdmin: `auth` brings its own user and login page; drop `user` and `loginPath`.",
		);
	}
	const auth = panelAuth(config.auth, { ...panel, brand: config.brand }, sessions);
	assertNoAuthCollision(auth, config.pages);
	return auth;
}

/** The panel with the auth pages in: its login path, and Profile on top of the user menu. */
export function authConfig(config: AdminConfig, auth: PanelAuth): AdminConfig {
	const profile = auth.profileLink === null ? [] : [auth.profileLink];
	return {
		...config,
		pages: [...auth.pages, ...config.pages],
		loginPath: auth.loginPath,
		userMenuItems: [...profile, ...(config.userMenuItems ?? [])],
	};
}

/** The user the context and the client see: the row, presented. */
export const presentedUser =
	(auth: PanelAuth): NonNullable<AdminConfig["user"]> =>
	async (request) => {
		const row = await auth.runtime.row(request);
		return row === null ? null : auth.runtime.present(row);
	};
