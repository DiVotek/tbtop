import { beforeEach, describe, expect, test } from "bun:test";
import { db, driver, hostRules, pages } from "../example/posts";
import { createAdmin, definePage } from "../src";
import { quickjsEngine } from "../src/adapters/quickjs";
import { type CodeEngine, declaration, runTool } from "../src/server/mcp/codemode";

const seed = structuredClone(db.posts);
beforeEach(() => {
	db.posts = structuredClone(seed);
});

const secret = definePage({
	path: "secret",
	title: "Secret",
	authorize: () => false,
	view: (s) => s.stack([]),
});

const make = (codemode?: { timeoutMs?: number; maxCalls?: number }) =>
	createAdmin({
		allowGuests: true,
		prefix: "/admin",
		pages: [...pages, secret],
		driver,
		hostRules,
		mcp: {
			authenticate: () => ({ name: "agent" }),
			...(codemode === undefined
				? {}
				: { codemode: { engine: quickjsEngine(), ...codemode } }),
		},
	});

const admin = make({});

async function rpc(app: ReturnType<typeof make>, method: string, params: unknown = {}) {
	const res = await app.handle(
		new Request("http://x/admin/mcp", {
			method: "POST",
			headers: { "content-type": "application/json" },
			body: JSON.stringify({ jsonrpc: "2.0", id: 1, method, params }),
		}),
	);
	if (res === null) {
		throw new TypeError("the MCP route fell through");
	}
	return (await res.json()) as {
		result: { tools: { name: string; description: string }[] } & {
			content: { text: string }[];
			isError?: boolean;
		};
	};
}

async function run(code: string, app = admin) {
	const body = await rpc(app, "tools/call", { name: "run", arguments: { code } });
	return {
		data: JSON.parse(body.result.content[0]?.text ?? "null"),
		isError: body.result.isError === true,
	};
}

describe("MCP codemode (run)", () => {
	test("is listed only with an engine, after the panel tools, typed from their schemas", async () => {
		const off = await rpc(make(), "tools/list");
		expect(off.result.tools.map((tool) => tool.name)).toEqual(["search", "query", "execute"]);
		const on = await rpc(admin, "tools/list");
		expect(on.result.tools.map((tool) => tool.name)).toEqual([
			"search",
			"query",
			"execute",
			"run",
		]);
		const description = on.result.tools[3]?.description ?? "";
		expect(description).toStartWith("Experimental.");
		expect(description).toContain("20s and 500 calls at most.");
		expect(description).toContain(
			'  /** Read rows of a table found by search(). */\n  query(args: { columnSearch?: Record<string, any>; deps?: Record<string, any>; dir?: "asc" | "desc";',
		);
		expect(description).toContain("tab?: string; table?: string }): any;");
		expect(description).toContain("selection?: string[] }): any;");
		expect(description).toContain("declare const console: { log(...v: any[]): void };");
	});

	test("calls the tools as functions and returns the value with logs and the call count", async () => {
		const { data, isError } = await run(`
			const index = admin.search();
			const rows = admin.query({ page: "posts", table: "posts" }).data;
			console.log("rows", rows.length, { first: rows[0]._key });
			return { pages: index.pages.length > 0, titles: rows.map((row) => row._key) };
		`);
		expect(isError).toBe(false);
		const direct = await rpc(admin, "tools/call", {
			name: "query",
			arguments: { page: "posts", table: "posts" },
		});
		const rows = JSON.parse(direct.result.content[0]?.text ?? "{}").data as { _key: unknown }[];
		expect(data).toEqual({
			result: { pages: true, titles: rows.map((row) => row._key) },
			logs: [`rows ${rows.length} {"first":${JSON.stringify(rows[0]?._key)}}`],
			calls: 2,
		});
	});

	test("writes through execute with the same checks as a direct call", async () => {
		const { data } = await run(`
			for (const title of ["One", "Two"]) {
				admin.execute({ id: "posts/new:post", form: { title, slug: title.toLowerCase(), body: "x", status: "draft" } });
			}
			return admin.query({ page: "posts", table: "posts", search: "One" }).data.length;
		`);
		expect(data.result).toBe(1);
		expect(db.posts.map((post) => post.title)).toContain("Two");
	});

	test("a refusal throws an Error whose message is the tool's JSON answer", async () => {
		const { data } = await run(`
			try { admin.search({ page: "secret" }); } catch (error) { return JSON.parse(error.message); }
		`);
		expect(data.result.message).toStartWith("Forbidden");
		const invalid = await run(`
			try { admin.execute({ id: "posts/new:post", form: {} }); } catch (error) { return JSON.parse(error.message); }
		`);
		expect(invalid.data.result).toMatchObject({
			message: "Validation failed; nothing was run.",
		});
		expect(Object.keys(invalid.data.result.errors)).toContain("title");
	});

	test("an uncaught error names the calls that already ran", async () => {
		const { data, isError } = await run(
			`admin.search(); console.log("before"); throw new TypeError("nope");`,
		);
		expect(isError).toBe(true);
		expect(data).toEqual({
			message: "The script stopped after 1 call: TypeError: nope",
			logs: ["before"],
			calls: 1,
		});
	});

	test("the sandbox has no network, files or host globals", async () => {
		const { data } = await run(
			`return [typeof fetch, typeof require, typeof process, typeof Bun, typeof __admin, typeof setTimeout];`,
		);
		expect(data.result).toEqual(Array(6).fill("undefined"));
	});

	test("the call limit stops the script, even one that catches", async () => {
		const { data, isError } = await run(
			`let n = 0; while (true) { try { admin.search(); n++; } catch (e) {} } return n;`,
			make({ maxCalls: 3 }),
		);
		expect(isError).toBe(true);
		expect(data).toMatchObject({
			message: "The script stopped after 3 calls: The script made more than 3 calls.",
			calls: 3,
		});
	});

	test("the time limit interrupts a busy loop", async () => {
		const { data, isError } = await run(`while (true) {}`, make({ timeoutMs: 200 }));
		expect(isError).toBe(true);
		expect(data.message).toBe("The script stopped after 0 calls: The script ran out of time.");
	});

	test("arguments that are not an object are refused", async () => {
		const { data } = await run(`admin.query([1]);`);
		expect(data.message).toBe(
			"The script stopped after 0 calls: TypeError: admin.query() takes an object of arguments.",
		);
	});

	test("the heap limit stops a script that allocates", async () => {
		const app = createAdmin({
			allowGuests: true,
			prefix: "/admin",
			pages,
			driver,
			mcp: {
				authenticate: () => ({ name: "agent" }),
				codemode: { engine: quickjsEngine({ memoryBytes: 2 * 1024 * 1024 }) },
			},
		});
		const { data, isError } = await run(
			`const a = []; while (true) a.push({ n: a.length, s: "v" + a.length });`,
			app as never,
		);
		expect(isError).toBe(true);
		expect(data.message).toBe(
			"The script stopped after 0 calls: The script used more than 2 MiB.",
		);
	});

	test("scripts running at once each get a module: a module holds one suspended call", async () => {
		const answers = await Promise.all(
			[1, 2, 3].map((n) => run(`admin.search(); admin.search(); return ${n};`)),
		);
		expect(answers.map(({ data }) => data.result)).toEqual([1, 2, 3]);
	});

	test("a long log line is cut at 2000 code points, never inside a surrogate pair", async () => {
		const { data } = await run(`console.log("😀".repeat(2001));`);
		expect(Array.from(data.logs[0] as string)).toHaveLength(2000);
		expect(data.logs[0]).toBe("😀".repeat(2000));
	});

	test("an engine that never starts the clock still runs on the server's clock", async () => {
		const engine: CodeEngine = {
			async run(_code, api) {
				for (;;) {
					await api.search?.({});
				}
			},
		};
		const app = createAdmin({
			allowGuests: true,
			prefix: "/admin",
			pages,
			driver,
			mcp: { authenticate: () => ({}), codemode: { engine, timeoutMs: 100, maxCalls: 1e9 } },
		});
		const { data } = await run("return 1;", app as never);
		expect(data.message).toEndWith("The script ran past 0.1s.");
	});

	test("a tool call that never answers stops at the deadline and frees the sandbox", async () => {
		const hung = {
			name: "hang",
			description: "Never answers.",
			inputSchema: { type: "object", properties: {} },
			annotations: { readOnlyHint: true },
			call: () => new Promise<never>(() => {}),
		};
		const tool = runTool([hung], { engine: quickjsEngine(), timeoutMs: 100 });
		const first = await tool.call({ code: "admin.hang({}); return 1;" });
		expect(JSON.parse(first.content[0]?.text ?? "null").message).toEndWith(
			"The script ran past 0.1s while its last call was still running; that call may still complete.",
		);
		const again = runTool([], { engine: quickjsEngine(), timeoutMs: 1000 });
		expect(
			JSON.parse((await again.call({ code: "return 2;" })).content[0]?.text ?? "null"),
		).toEqual({ result: 2, logs: [], calls: 0 });
	});

	test("a script queued on one given module gives up at its deadline", async () => {
		const { newQuickJSAsyncWASMModule } = await import("quickjs-emscripten");
		const engine = quickjsEngine({ module: await newQuickJSAsyncWASMModule() });
		const [first, second] = await Promise.all([
			runTool([], { engine, timeoutMs: 300 }).call({ code: "for (;;) {}" }),
			runTool([], { engine, timeoutMs: 50 }).call({ code: "return 1;" }),
		]);
		expect(JSON.parse(first.content[0]?.text ?? "null").message).toEndWith(
			"The script ran out of time.",
		);
		expect(JSON.parse(second.content[0]?.text ?? "null").message).toEndWith(
			"The server is busy: no sandbox came free in time.",
		);
	});

	test("tools that would be the same admin.* function are refused", () => {
		const tool = (name: string) => ({
			name,
			description: "",
			inputSchema: {},
			annotations: {},
			call: () => Promise.reject(new Error("unused")),
		});
		expect(() =>
			runTool([tool("site_save"), tool("site-save")], { engine: quickjsEngine() }),
		).toThrow("two tools would be the same admin.* function");
		expect(() => runTool([tool("run")], { engine: quickjsEngine() })).toThrow();
	});

	test("an empty script is refused without running", async () => {
		expect((await run("  ")).data).toEqual({ message: "Pass the script as `code`." });
	});

	test("declaration() turns tool schemas into one typed function per tool", () => {
		const text = declaration([
			{
				name: "save_page",
				description: "Save a page. Long text.",
				inputSchema: {
					type: "object",
					properties: { id: { type: "integer" } },
					required: ["id"],
				},
				annotations: {},
				call: async () => ({ content: [] }),
			},
		]);
		expect(text).toContain("  /** Save a page. */\n  savePage(args: { id: number }): any;");
	});
});
