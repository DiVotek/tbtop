/**
 * Runs the core inside workerd (`wrangler dev`) and drives it over HTTP: a
 * Node-only API that bundles fine but fails at runtime shows up here.
 */
const WRANGLER = "wrangler@4.151.3";
const BASE = "http://127.0.0.1:8787";

interface Probe {
	name: string;
	init?: RequestInit;
	path: string;
	status: number;
	contains?: string;
}

const PROBES: Probe[] = [
	{ name: "page HTML", path: "/admin/posts", status: 200, contains: 'data-page="app"' },
	{ name: "table JSON", path: "/admin/posts/tables/posts", status: 200, contains: '"_key":' },
	{
		name: "Inertia form submit",
		path: "/admin/posts/2/edit/forms/post",
		init: {
			method: "POST",
			body: JSON.stringify({ title: "" }),
			headers: { "content-type": "application/json", "x-inertia": "true" },
			redirect: "manual",
		},
		status: 303,
	},
	{
		name: "private upload (multipart, AES cookie, HMAC URL)",
		path: "/admin/files/uploads/doc",
		init: { method: "POST", body: uploadBody() },
		status: 200,
		contains: "/admin/files/uploads/doc/view?path=docs%2F",
	},
	{
		name: "media library upload (built-in SVG sanitizer)",
		path: "/admin/api/media/upload",
		init: { method: "POST", body: mediaBody() },
		status: 201,
		contains: '"mime":"image/svg+xml"',
	},
	{
		name: "UI locale switch",
		path: "/admin/locale",
		init: {
			method: "POST",
			body: JSON.stringify({ locale: "uk" }),
			headers: { "content-type": "application/json", "x-inertia": "true" },
			redirect: "manual",
		},
		status: 303,
	},
	{
		name: "MCP query over JSON-RPC",
		path: "/admin/mcp",
		init: {
			method: "POST",
			body: JSON.stringify({
				jsonrpc: "2.0",
				id: 1,
				method: "tools/call",
				params: { name: "query", arguments: { page: "posts", table: "posts" } },
			}),
			headers: { "content-type": "application/json", authorization: "Bearer check" },
		},
		status: 200,
		contains: "Bun and TanStack",
	},
	{
		name: "auth sign-in (rate limiter, session, remember cookie)",
		path: "/auth/login/forms/login",
		init: {
			method: "POST",
			body: JSON.stringify({ email: "check@x.dev", password: "pw", remember: true }),
			headers: { "content-type": "application/json", "x-inertia": "true" },
			redirect: "manual",
		},
		status: 303,
	},
	{
		name: "auth reset link (HMAC token)",
		path: "/auth/forgot-password/forms/forgot",
		init: {
			method: "POST",
			body: JSON.stringify({ email: "check@x.dev" }),
			headers: {
				"content-type": "application/json",
				"x-inertia": "true",
				referer: "/auth/forgot-password",
			},
			redirect: "manual",
		},
		status: 303,
		contains: "",
	},
];

function uploadBody(): FormData {
	const body = new FormData();
	body.append("file", new File(["%PDF-1.7"], "a.pdf"));
	return body;
}

function mediaBody(): FormData {
	const body = new FormData();
	const svg = '<svg xmlns="http://www.w3.org/2000/svg"><script>x()</script><rect/></svg>';
	body.append("file", new File([svg], "logo.svg"));
	return body;
}

async function waitForServer(): Promise<void> {
	for (let attempt = 0; attempt < 60; attempt++) {
		const up = await fetch(BASE).then(
			() => true,
			() => false,
		);
		if (up) {
			return;
		}
		await Bun.sleep(1000);
	}
	throw new Error("wrangler dev did not start within 60s");
}

async function probe({ name, path, init, status, contains }: Probe): Promise<string | null> {
	const res = await fetch(`${BASE}${path}`, init);
	const body = await res.text();
	if (res.status !== status) {
		return `${name}: expected ${status}, got ${res.status}: ${body.slice(0, 300)}`;
	}
	return contains !== undefined && !body.includes(contains)
		? `${name}: missing ${contains}`
		: null;
}

const server = Bun.spawn(["bunx", WRANGLER, "dev", "--ip", "127.0.0.1", "--port", "8787"], {
	cwd: import.meta.dir,
	stdout: "inherit",
	stderr: "inherit",
});
try {
	await waitForServer();
	const failures = (await Promise.all(PROBES.map(probe))).filter((f) => f !== null);
	if (failures.length > 0) {
		console.error(failures.join("\n"));
		process.exitCode = 1;
	} else {
		console.log(`workerd: ${PROBES.length} probes passed`);
	}
} finally {
	server.kill();
}
