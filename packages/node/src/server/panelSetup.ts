import { type PanelAuth } from "../auth";
import { authConfig, presentedUser, withAuth } from "../auth/panel";
import type { AdminConfig } from "./config";
import { rootView as defaultRootView } from "./inertia/html";
import { memorySessions } from "./inertia/memorySession";
import { SESSION_USER, type SessionStore, sessionCache } from "./inertia/session";
import { assertLocaleHooks, uiLocales } from "./locale";
import { assertNoCollision } from "./mcp";
import type { PanelView } from "./pageResponse";
import { assertPanelLook } from "./panel";

export interface PanelSetup {
	prefix: string;
	sessions: (request: Request) => Promise<SessionStore>;
	auth: PanelAuth | null;
	config: AdminConfig;
	panel: PanelView;
	readUser: NonNullable<AdminConfig["user"]>;
}

function assertConfig(config: AdminConfig): void {
	assertPanelLook(config);
	assertLocaleHooks(config);
	if (config.mcp !== undefined) {
		assertNoCollision(config.mcp, config.pages);
	}
}

const pollOf = (config: AdminConfig): number | null =>
	config.notifications ? (config.notifications.pollInterval ?? 30) : null;

/** createAdmin()'s config, checked and filled in: sessions, auth pages, the panel view. */
export function panelSetup(input: AdminConfig): PanelSetup {
	const prefix = input.prefix.replace(/\/+$/, "");
	const id = input.id ?? "admin";
	// Each panel's default session is its own: signing in to one leaves the others alone.
	const own = { cookie: `tbtop_${id}_session`, path: prefix || "/" };
	const sessions = sessionCache(input.session ?? memorySessions(own));
	const auth = withAuth(input, { id, prefix }, sessions);
	const config = auth === null ? input : authConfig(input, auth);
	assertConfig(config);
	const panel: PanelView = {
		...config,
		id,
		prefix,
		locales: uiLocales(config),
		uploads: config,
		pollInterval: pollOf(config),
		version: config.version ?? null,
		rootView: config.rootView ?? defaultRootView(),
	};
	const fromSession: PanelSetup["readUser"] = (_, session) => session.get(SESSION_USER);
	const readUser = auth === null ? (config.user ?? fromSession) : presentedUser(auth);
	return { prefix, sessions, auth, config, panel, readUser };
}
