import type { PanelAuth } from "../auth";
import { rememberIntended } from "../auth/flow";
import { authGate } from "../auth/gates";
import type { AdminConfig } from "./config";
import { json } from "./http";
import { isInertia, redirectTo } from "./inertia/protocol";
import type { PageDef } from "./page";

interface GateServer {
	readonly config: AdminConfig;
	readonly auth: PanelAuth | null;
	hasUser(request: Request): Promise<boolean>;
}

interface Target {
	target: PageDef;
	/** A JSON endpoint: a guest gets 401 instead of the login redirect. */
	json401: boolean;
}

/**
 * The `auth` middleware: a guest visiting a non-public page goes to the
 * login page; the JSON endpoints answer 401.
 */
async function denyGuest(server: GateServer, request: Request, { target, json401 }: Target) {
	const { loginPath, allowGuests } = server.config;
	if (target.public === true || (await server.hasUser(request))) {
		return null;
	}
	if (loginPath === undefined) {
		return allowGuests === true ? null : json({ message: "Unauthenticated." }, 401);
	}
	if (json401 && !isInertia(request)) {
		return json({ message: "Unauthenticated." }, 401);
	}
	if (server.auth !== null) {
		await rememberIntended(server.auth.runtime, request);
	}
	return redirectTo(loginPath);
}

/** denyGuest(), then the auth pages' own gates while the panel has `auth`. */
export async function pageGates(
	server: GateServer,
	request: Request,
	target: Target,
): Promise<Response | null> {
	const denied = await denyGuest(server, request, target);
	if (denied !== null || server.auth === null) {
		return denied;
	}
	return authGate(server.auth.runtime, request, { page: target.target, json: target.json401 });
}
