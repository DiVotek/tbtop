import { driver, hostRules, pages } from "../example/posts";
import {
	cookieSessions,
	createAdmin,
	definePage,
	memoryDisk,
	memoryMedia,
	memoryUsers,
} from "../src";

// Build-only fixture: proves the core runs on Cloudflare Workers
// (`bun run check:workers`). Not a deployable app.
const files = definePage({
	path: "files",
	title: "Files",
	view: (s) => s.form("files", [s.upload("doc").visibility("private").directory("docs")]),
});

const admin = createAdmin({
	allowGuests: true,
	prefix: "/admin",
	pages: [...pages, files],
	driver,
	hostRules,
	session: cookieSessions({ secret: "workers-check-only-not-a-real-secret" }),
	secret: "workers-check-only-app-key",
	disks: { public: memoryDisk() },
	media: { store: memoryMedia() },
	locales: ["en", "uk"],
	mcp: {
		authenticate: (request) =>
			request.headers.get("authorization") === "Bearer check" ? { name: "agent" } : null,
	},
});

// Auth pages on Web Crypto only: HMAC links, AES-GCM secrets, TOTP. Plain-text "hashes" are fixture-only.
const auth = createAdmin({
	id: "auth",
	prefix: "/auth",
	pages: [definePage({ path: "home", title: "Home", view: (s) => s.displayText("home") })],
	session: cookieSessions({ secret: "workers-check-only-not-a-real-secret" }),
	auth: {
		users: memoryUsers([{ id: 1, name: "Check", email: "check@x.dev", password: "plain:pw" }]),
		passwords: {
			hash: (plain) => `plain:${plain}`,
			verify: (plain, hash) => hash === `plain:${plain}`,
		},
		secret: "workers-check-only-auth-secret-0123456789",
		appUrl: "https://check.example",
		mail: { resetPassword: () => {} },
		twoFactor: true,
	},
});

export default {
	async fetch(request: Request): Promise<Response> {
		const response = (await admin.handle(request)) ?? (await auth.handle(request));
		return response ?? new Response("Not found", { status: 404 });
	},
};
