import {
	createAdmin,
	memorySessions,
	memoryUsers,
	rootView,
	type ViteManifest,
	viteTags,
} from "@tbtop/admin";
import { driver, hostRules, pages } from "@tbtop/admin/example/posts";

const production = process.env.NODE_ENV === "production";
const ENTRY = "src/client.tsx";
const MANIFEST = "public/build/.vite/manifest.json";

/** The Inertia asset version: a hash of the build manifest, so a deploy reloads open tabs. */
async function buildVersion(): Promise<string | null> {
	if (!production) {
		return null;
	}
	return Bun.hash(await Bun.file(MANIFEST).text()).toString(36);
}

async function assets(): Promise<string> {
	if (!production) {
		return viteTags({ entry: ENTRY, devServer: "http://localhost:5173" });
	}
	const manifest = (await Bun.file(MANIFEST).json()) as ViteManifest;
	return viteTags({ entry: ENTRY, manifest });
}

/**
 * DEMO ONLY, never deploy: admin@admin.com / password is a public login, which is why
 * server.ts binds to loopback. A real app passes kyselyUsers(db), its mailer and APP_KEY.
 */
if (production && process.env.TBTOP_DEMO !== "1") {
	throw new Error("The demo's public login must not run in production: set TBTOP_DEMO=1 to insist.");
}
if (production && process.env.APP_KEY === undefined) {
	throw new Error("Set APP_KEY (32+ characters) to run the demo in production mode.");
}
const users = memoryUsers([
	{
		id: 1,
		name: "Admin",
		email: "admin@admin.com",
		password: await Bun.password.hash("password"),
		email_verified_at: "2026-01-01 00:00:00",
	},
]);

const printLink = (kind: string) => (user: { email: string }, url: string) =>
	console.log(`[mail] ${kind} for ${user.email}: ${url}`);

export const admin = createAdmin({
	prefix: "/admin",
	brand: "tbtop · node",
	pages,
	navigationGroups: [{ key: "Content", icon: "file-text", description: "Posts and drafts" }],
	navigationItems: [
		{ label: "Docs", url: "https://github.com/DiVotek/tbtop", icon: "book-open", newTab: true },
	],
	userMenuItems: [{ label: "Source", url: "https://github.com/DiVotek/tbtop", icon: "github" }],
	commandPalette: {
		commands: [{ label: "New post", url: "/admin/posts/new", icon: "plus", keywords: ["create"] }],
	},
	driver,
	hostRules,
	session: memorySessions({ secure: production }),
	auth: {
		users,
		passwords: { hash: (plain) => Bun.password.hash(plain), verify: (plain, hash) => Bun.password.verify(plain, hash) },
		secret: process.env.APP_KEY ?? "node-demo-only-secret-change-me-0123456789",
		appUrl: process.env.APP_URL ?? `http://localhost:${process.env.PORT ?? 3000}`,
		mail: { resetPassword: printLink("Reset password"), verifyEmail: printLink("Verify email") },
		emailVerification: true,
		twoFactor: true,
	},
	version: await buildVersion(),
	rootView: rootView({ head: await assets() }),
});
