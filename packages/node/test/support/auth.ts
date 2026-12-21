import { type AuthConfig, type AuthUserRow, createAdmin, definePage, memoryUsers } from "../../src";
import { decrypt } from "../../src/auth/crypto";
import { currentStep, totpCode } from "../../src/auth/totp";
import { browser, type Visit } from "./browser";

export const SECRET = "a-test-secret-that-is-long-enough-for-auth!!";

export const hasher = {
	hash: (plain: string) => Bun.password.hash(plain, { algorithm: "bcrypt", cost: 4 }),
	verify: (plain: string, hash: string) => Bun.password.verify(plain, hash),
};

export interface Mailbox {
	resets: { user: AuthUserRow; url: string }[];
	verifications: { user: AuthUserRow; url: string }[];
}

const posts = definePage({
	path: "posts",
	title: "Posts",
	nav: { label: "Posts" },
	view: (s) => s.displayText("posts"),
});

/** A panel with the package's auth over one user, Max, whose password is `secret-password`. */
export async function authPanel(options: Partial<AuthConfig> = {}, row: Partial<AuthUserRow> = {}) {
	const users = memoryUsers<AuthUserRow>([
		{
			id: 1,
			name: "Max",
			email: "max@x.dev",
			password: await hasher.hash("secret-password"),
			...row,
		},
	]);
	const mailbox: Mailbox = { resets: [], verifications: [] };
	const admin = createAdmin({
		prefix: "/admin",
		pages: [posts],
		version: "v1",
		auth: {
			users,
			passwords: hasher,
			secret: SECRET,
			appUrl: "http://x",
			mail: {
				resetPassword: (user, url) => void mailbox.resets.push({ user, url }),
				verifyEmail: (user, url) => void mailbox.verifications.push({ user, url }),
			},
			...options,
		},
	});
	return { admin, users, mailbox, visit: () => browser(admin) };
}

export const submit = (visit: Visit, url: string, body: unknown) =>
	visit(url, {
		method: "POST",
		body: JSON.stringify(body),
		inertia: true,
		headers: { referer: `http://x${url.replace(/\/forms\/.*$/, "")}` },
	});

export const action = (visit: Visit, url: string, payload: unknown) =>
	visit(url, {
		method: "POST",
		body: JSON.stringify({ payload }),
		headers: { accept: "application/json" },
	});

export const signIn = (visit: Visit, password = "secret-password", remember = false) =>
	submit(visit, "/admin/login/forms/login", { email: "max@x.dev", password, remember });

/** The page's Inertia props (errors and flash included). */
export async function props(visit: Visit, url: string): Promise<Record<string, unknown>> {
	const res = await visit(url, { inertia: true });
	return ((await res.json()) as { props: Record<string, unknown> }).props;
}

/** The code an authenticator app shows now for the user's stored secret. */
export async function currentCode(row: AuthUserRow, step = currentStep()): Promise<string> {
	const secret = await decrypt(SECRET, String(row.two_factor_secret));
	return (await totpCode(String(secret), step)) ?? "";
}
