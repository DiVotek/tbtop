import type {
	QuickJSAsyncContext,
	QuickJSAsyncWASMModule,
	QuickJSHandle,
} from "quickjs-emscripten";
import {
	type CodeEngine,
	CodeError,
	type HostFunction,
	MAX_LOG_LINE,
	MAX_LOG_LINES,
} from "../server/mcp/codemode";

export interface QuickJSEngineOptions {
	/**
	 * The asyncify QuickJS module, or a function that makes one. A module
	 * runs one script at a time: a function lets concurrent scripts each
	 * get one (made on demand, then reused, at most 8 at once; more scripts
	 * wait their turn); a module makes them take turns. Default:
	 * `newQuickJSAsyncWASMModule()` of `quickjs-emscripten`, pooled per process. On Cloudflare Workers, which compile no wasm at runtime,
	 * pass a function that builds one from an imported `.wasm` variant.
	 */
	module?: QuickJSAsyncWASMModule | (() => Promise<QuickJSAsyncWASMModule>);
	/** Heap limit of one sandbox, default 64 MiB. */
	memoryBytes?: number;
}

type Factory = () => Promise<QuickJSAsyncWASMModule>;

/**
 * Asyncify modules, reused: a module holds one suspended host call at a
 * time, so each running script takes a module of its own and gives it back.
 * The pool grows to the number of scripts running at once.
 */
class ModulePool {
	private readonly idle: QuickJSAsyncWASMModule[] = [];
	private readonly waiting: ((module: QuickJSAsyncWASMModule) => void)[] = [];
	private made = 0;

	constructor(
		private readonly create: Factory,
		private readonly max = 8,
	) {}

	/** Runs `work` on a module; waiting for one ends at `waitUntil` (epoch ms). */
	async use<T>(
		work: (module: QuickJSAsyncWASMModule) => Promise<T>,
		waitUntil: number,
	): Promise<T> {
		const module = await this.take(waitUntil);
		try {
			return await work(module);
		} finally {
			this.give(module);
		}
	}

	/** An idle module, a new one under the cap, or the next one given back. */
	private take(waitUntil: number): Promise<QuickJSAsyncWASMModule> {
		const idle = this.idle.pop();
		if (idle !== undefined) {
			return Promise.resolve(idle);
		}
		if (this.made < this.max) {
			this.made++;
			return this.create().catch((error: unknown) => {
				this.made--;
				throw error;
			});
		}
		return new Promise((resolve, reject) => {
			const waiter = (module: QuickJSAsyncWASMModule) => {
				clearTimeout(timer);
				resolve(module);
			};
			const timer = setTimeout(
				() => {
					this.waiting.splice(this.waiting.indexOf(waiter), 1);
					reject(new CodeError("The server is busy: no sandbox came free in time."));
				},
				Math.max(0, waitUntil - Date.now()),
			);
			this.waiting.push(waiter);
		});
	}

	private give(module: QuickJSAsyncWASMModule): void {
		const next = this.waiting.shift();
		if (next === undefined) {
			this.idle.push(module);
		} else {
			next(module);
		}
	}
}

/** A given module serves one script at a time; the next waits its turn. */
class SingleModule {
	private queue: Promise<unknown> = Promise.resolve();

	constructor(private readonly module: QuickJSAsyncWASMModule) {}

	use<T>(work: (module: QuickJSAsyncWASMModule) => Promise<T>, _waitUntil: number): Promise<T> {
		const turn = this.queue.then(() => work(this.module));
		this.queue = turn.then(
			() => null,
			() => null,
		);
		return turn;
	}
}

let shared: ModulePool | undefined;

/** One pool per process for every engine without a module of its own: a module costs megabytes. */
function defaultPool(): ModulePool {
	shared ??= new ModulePool(async () =>
		(await import("quickjs-emscripten")).newQuickJSAsyncWASMModule(),
	);
	return shared;
}

function poolOf(given: QuickJSEngineOptions["module"]): ModulePool | SingleModule {
	if (given === undefined) {
		return defaultPool();
	}
	return typeof given === "function" ? new ModulePool(given) : new SingleModule(given);
}

/** What console.log prints for one argument: a string as is, anything else as JSON. */
const PRINT = `(v) => typeof v === "string" ? v : (() => { try { return JSON.stringify(v); } catch { return String(v); } })()`;

/**
 * The QuickJS sandbox for McpConfig.codemode (`npm i quickjs-emscripten`):
 * a fresh runtime per script with no globals but `admin` and `console`,
 * a heap limit, and an interrupt at the deadline. `admin.*` calls are
 * asyncified: the script sees them as synchronous.
 */
export function quickjsEngine(options: QuickJSEngineOptions = {}): CodeEngine {
	const pool = poolOf(options.module);
	return {
		run: (code, api, limits) =>
			pool.use(async (module) => {
				const ctx = module.newContext();
				const memoryBytes = options.memoryBytes ?? 64 * 1024 * 1024;
				ctx.runtime.setMemoryLimit(memoryBytes);
				ctx.runtime.setMaxStackSize(1024 * 1024);
				limits.start();
				ctx.runtime.setInterruptHandler(() => Date.now() > limits.deadline);
				const logs: string[] = [];
				try {
					install(ctx, api, logs);
					const source = `JSON.stringify((function () {\n${code}\n})() ?? null)`;
					const result = await ctx.evalCodeAsync(source, "run.js");
					if (result.error !== undefined) {
						const error = ctx.dump(result.error) as { message?: unknown } | unknown;
						result.error.dispose();
						throw new CodeError(messageOf(error, limits.deadline, memoryBytes), logs);
					}
					const text = ctx.getString(result.value);
					result.value.dispose();
					return { value: text === undefined ? null : JSON.parse(text), logs };
				} finally {
					ctx.dispose();
				}
			}, limits.deadline),
	};
}

function messageOf(error: unknown, deadline: number, memoryBytes: number): string {
	if (Date.now() > deadline) {
		return "The script ran out of time.";
	}
	if (error === null || typeof error !== "object" || !("message" in error)) {
		return String(error);
	}
	const { name, message } = error as { name?: unknown; message?: unknown };
	// What QuickJS's allocator raises, matched exactly: a script's own message is not enough.
	if (name === "InternalError" && message === "out of memory") {
		return `The script used more than ${Math.floor(memoryBytes / 1048576)} MiB.`;
	}
	return typeof name === "string" && name !== "Error"
		? `${name}: ${String(message)}`
		: String(message);
}

/** `admin.<name>` per host function, and console.log into `logs`. */
function install(ctx: QuickJSAsyncContext, api: Record<string, HostFunction>, logs: string[]) {
	const admin = ctx.newObject();
	for (const [name, call] of Object.entries(api)) {
		const fn = ctx.newAsyncifiedFunction(name, async (args?: QuickJSHandle) => {
			const input = args === undefined ? {} : JSON.parse(jsonOf(ctx, args));
			try {
				return ctx.newString(JSON.stringify((await call(input)) ?? null));
			} catch (thrown) {
				return {
					error: ctx.newError(thrown instanceof Error ? thrown.message : String(thrown)),
				};
			}
		});
		ctx.setProp(admin, `__${name}`, fn);
		fn.dispose();
	}
	ctx.setProp(ctx.global, "__admin", admin);
	admin.dispose();
	const sink = ctx.newFunction("log", (line: QuickJSHandle) => {
		if (logs.length < MAX_LOG_LINES) {
			// Code points, not UTF-16 units: no lone surrogate, the same cut as Go.
			logs.push(
				Array.from(ctx.getString(line) ?? "")
					.slice(0, MAX_LOG_LINE)
					.join(""),
			);
		}
	});
	ctx.setProp(ctx.global, "__log", sink);
	sink.dispose();
	const names = JSON.stringify(Object.keys(api));
	const setup = ctx.evalCode(`(() => {
		const raw = __admin, log = __log, print = ${PRINT};
		const admin = {};
		for (const name of ${names}) {
			admin[name] = (args) => {
				if (args !== undefined && (args === null || typeof args !== "object" || Array.isArray(args))) throw new TypeError("admin." + name + "() takes an object of arguments.");
				return JSON.parse(raw["__" + name](args === undefined ? undefined : JSON.stringify(args)));
			};
		}
		globalThis.admin = Object.freeze(admin);
		globalThis.console = Object.freeze({ log: (...v) => log(v.map(print).join(" ")) });
		delete globalThis.__admin;
		delete globalThis.__log;
	})()`);
	ctx.unwrapResult(setup).dispose();
}

/** A JS string the guest passed (its args, already JSON) as host text. */
function jsonOf(ctx: QuickJSAsyncContext, handle: QuickJSHandle): string {
	return ctx.typeof(handle) === "string" ? (ctx.getString(handle) ?? "{}") : "{}";
}
