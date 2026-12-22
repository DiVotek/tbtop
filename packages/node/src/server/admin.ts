import { authRoute, type PanelAuth } from "../auth";
import { materialize, runWithContext } from "../dsl";
import { expectsJson, notFoundOr, notFoundPage } from "./chrome/errorPage";
import { homeHref } from "./chrome/navigation";
import type { AdminConfig } from "./config";
import { ENDPOINTS, routeEndpoints } from "./endpoints";
import { isCrossSite } from "./guard";
import { decodable, errorResponse, HttpError, json, stripPrefix } from "./http";
import { type McpConfig, mcpPath, mcpRoute, serveMcp } from "./mcp";
import { MediaLibrary } from "./media/library";
import { panelRoute } from "./panelRoutes";

export { HttpError };

import { pageGates } from "./guestGate";
import { redirectTo } from "./inertia/protocol";
import { SESSION_USER, type SessionStore } from "./inertia/session";
import { currentLocale, localeContext } from "./locale";
import type { PageDef } from "./page";
import { type AdminPageProps, buildPageProps } from "./pageProps";
import { type PanelView, pageResponse } from "./pageResponse";
import { panelSetup } from "./panelSetup";
import { findPage, resolvePage } from "./resolve";
import { registerVersion, userFor } from "./testing";

export type { AdminConfig } from "./config";
export type { AdminPageProps } from "./pageProps";

/** The panel's request plumbing: session, user, context, the guest gate. */
class AdminServer {
	readonly prefix: string;
	readonly panel: PanelView;
	readonly media: MediaLibrary | null;
	readonly sessions: (request: Request) => Promise<SessionStore>;
	readonly config: AdminConfig;
	readonly auth: PanelAuth | null;
	private readonly readUser: NonNullable<AdminConfig["user"]>;

	constructor(input: AdminConfig) {
		const setup = panelSetup(input);
		this.prefix = setup.prefix;
		this.sessions = setup.sessions;
		this.auth = setup.auth;
		this.config = setup.config;
		this.panel = setup.panel;
		this.readUser = setup.readUser;
		this.media = MediaLibrary.for(this.config);
	}

	/** Runs in the request's context; an HttpError becomes its JSON response. */
	async inContext<T>(
		request: Request,
		run: () => Promise<T>,
		as?: unknown,
	): Promise<T | Response> {
		const session = await this.sessions(request);
		const user = as ?? (await userFor(request, () => this.readUser(request, session))) ?? null;
		const locale = localeContext(this.config, await currentLocale(this.config, session, user));
		const extra = (await this.config.context?.(request)) ?? {};
		const unsavedGuard = this.config.unsavedGuard ?? true;
		return runWithContext({ user, unsavedGuard, ...locale, ...extra }, () =>
			run().catch(errorResponse),
		);
	}

	/** inContext(), plus the session's Set-Cookie on the way out. */
	async guarded(request: Request, run: () => Promise<Response>): Promise<Response> {
		const response = await this.inContext(request, run);
		const committed = (await (await this.sessions(request)).commit?.(response)) ?? response;
		return this.auth === null ? committed : this.auth.runtime.commit(request, committed);
	}

	/** Logout: the auth pages' full sign-out, else the user key alone. */
	async signOut(request: Request): Promise<void> {
		if (this.auth !== null) {
			return this.auth.runtime.signOut(request);
		}
		await (await this.sessions(request)).forget(SESSION_USER);
	}

	/** The `auth` middleware, then the auth pages' own (2FA, verified email, signed-in redirects). */
	gates(request: Request, target: PageDef, json401: boolean): Promise<Response | null> {
		return pageGates(this, request, { target, json401 });
	}

	/** Props for one page, for a host that renders through its own router (a TanStack loader). */
	async pageProps(request: Request): Promise<AdminPageProps | Response> {
		const path = stripPrefix(new URL(request.url).pathname, this.prefix) ?? "";
		const found = findPage(this.config.pages, path);
		if (found === null) {
			return json({ message: "Not found" }, 404);
		}
		const ctx = { params: found.params, request };
		const denied = await this.gates(request, found.page, false);
		if (denied !== null) {
			return denied;
		}
		return this.inContext(request, async () =>
			buildPageProps(await resolvePage(found.page, ctx), this.panel),
		);
	}

	async hasUser(request: Request): Promise<boolean> {
		const read = async () => this.readUser(request, await this.sessions(request));
		return (await userFor(request, read)) != null;
	}

	async endpoint(request: Request, path: string): Promise<Response | null> {
		const routed = routeEndpoints(this.config.pages, path);
		const match = routed.find((m) => m.endpoint.method === request.method);
		if (match === undefined) {
			return routed.length > 0 ? json({ message: "Method not allowed" }, 405) : null;
		}
		return this.guarded(request, async () => {
			const denied = await this.gates(request, match.page, true);
			if (denied !== null) {
				return denied;
			}
			const resolved = await resolvePage(match.page, { params: match.params, request });
			const body = await match.endpoint.run({
				resolved,
				request,
				args: match.args,
				options: this.config,
				session: await this.sessions(request),
			});
			return body instanceof Response ? body : json(await materialize(body));
		});
	}

	async page(request: Request, path: string): Promise<Response | null> {
		const found = request.method === "GET" ? findPage(this.config.pages, path) : null;
		if (found === null) {
			return null;
		}
		return this.guarded(request, async () => {
			const denied = await this.gates(request, found.page, false);
			const session = await this.sessions(request);
			return (
				denied ??
				pageResponse(this.panel, { request, session, found }).catch(
					notFoundOr(this.panel, request),
				)
			);
		});
	}

	/** Route::fallback(): any other GET under the prefix is the 404 page; the bare prefix goes home. */
	fallback(request: Request, path: string): Promise<Response> | null {
		if (!["GET", "HEAD"].includes(request.method) || expectsJson(request)) {
			return null;
		}
		return this.guarded(request, async () => {
			const auth = {
				signedIn: () => this.hasUser(request),
				loginPath: this.config.loginPath,
			};
			const home = path === "" ? await homeHref(this.panel, request, auth) : null;
			return home === null ? notFoundPage(this.panel, request) : redirectTo(home);
		});
	}

	/** The verification link: an auth route that is not a page. */
	authRoute(request: Request, path: string): Promise<Response> | null {
		const auth = this.auth;
		const route = auth === null ? null : authRoute(auth.runtime, request, path);
		return route === null ? null : this.guarded(request, () => route);
	}

	/** POST {prefix}/mcp: the agent's token instead of the session, the tools as its user. */
	mcp(request: Request, mcp: McpConfig): Promise<Response> {
		const { pages } = this.config;
		const run = () =>
			serveMcp(request, { config: mcp, prefix: this.prefix, pages, options: this.config });
		return mcpRoute(
			request,
			mcp,
			async (user) => (await this.inContext(request, run, user)) as Response,
		);
	}

	async handle(request: Request): Promise<Response | null> {
		const path = stripPrefix(new URL(request.url).pathname, this.prefix);
		if (path === null) {
			return null;
		}
		if (!decodable(path)) {
			return json({ message: "Malformed URL." }, 400);
		}
		const { mcp } = this.config;
		if (mcp !== undefined && path === mcpPath(mcp)) {
			return this.mcp(request, mcp);
		}
		if (isCrossSite(request, this.config.trustedOrigins)) {
			return json({ message: "Cross-site request refused." }, 403);
		}
		return (
			(await panelRoute(this, request, path)) ??
			(await this.authRoute(request, path)) ??
			(await this.endpoint(request, path)) ??
			(await this.page(request, path)) ??
			this.fallback(request, path)
		);
	}
}

export function createAdmin(config: AdminConfig) {
	const server = new AdminServer(config);
	return registerVersion(server.panel.version, {
		/**
		 * The whole panel as one Web-standard handler: pages (Inertia), the
		 * endpoint cluster, logout. Mount it in Bun.serve, Hono, Elysia or a Start
		 * server entry. Null means "not mine, fall through".
		 */
		handle: (request: Request) => server.handle(request),
		pageProps: (request: Request) => server.pageProps(request),
		/** The request's session store: a login handler puts the user here. */
		session: (request: Request) => server.sessions(request),
		id: server.panel.id,
		prefix: server.prefix,
		/** The media library (`config.media`), for the host's own imports and regenerate runs; null without one. */
		media: server.media,
		endpoints: ENDPOINTS,
	});
}

export type Admin = ReturnType<typeof createAdmin>;
