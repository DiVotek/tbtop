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
	 * The asyncify QuickJS module. Default: `newQuickJSAsyncWASMModule()` of
	 * `quickjs-emscripten`, loaded on the first run. On Cloudflare Workers,
	 * which compile no wasm at runtime, pass one built from an imported
	 * `.wasm` variant (see quickjs-emscripten's Workers notes).
	 */
	module?: QuickJSAsyncWASMModule | (() => Promise<QuickJSAsyncWASMModule>);
	/** Heap limit of one sandbox, default 64 MiB. */
	memoryBytes?: number;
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
	let loading: Promise<QuickJSAsyncWASMModule> | undefined;
	const load = () => {
		loading ??= (async () => {
			const given = options.module;
			if (given !== undefined) {
				return typeof given === "function" ? given() : given;
			}
			const { newQuickJSAsyncWASMModule } = await import("quickjs-emscripten");
			return newQuickJSAsyncWASMModule();
		})();
		return loading;
	};
	return {
		async run(code, api, limits) {
			const ctx = (await load()).newContext();
			const memoryBytes = options.memoryBytes ?? 64 * 1024 * 1024;
			ctx.runtime.setMemoryLimit(memoryBytes);
			ctx.runtime.setMaxStackSize(1024 * 1024);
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
		},
	};
}

function messageOf(error: unknown, deadline: number, memoryBytes: number): string {
	if (Date.now() > deadline) {
		return "The script ran out of time.";
	}
	if (/out of memory/i.test(JSON.stringify(error) ?? "")) {
		return `The script used more than ${Math.floor(memoryBytes / 1048576)} MiB.`;
	}
	if (error !== null && typeof error === "object" && "message" in error) {
		const { name, message } = error as { name?: unknown; message?: unknown };
		return typeof name === "string" && name !== "Error"
			? `${name}: ${String(message)}`
			: String(message);
	}
	return String(error);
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
			logs.push((ctx.getString(line) ?? "").slice(0, MAX_LOG_LINE));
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
