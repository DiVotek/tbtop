import type { ToolResult } from "./answer";
import type { McpTool } from "./rpc";

/**
 * One host function a script calls as `admin.<name>(args)`. It answers the
 * tool's result; a refusal rejects with an Error whose message is the tool's
 * JSON answer, so the script can catch it and read `message`/`errors`.
 */
export type HostFunction = (args: unknown) => Promise<unknown>;

/** The JS sandbox `run` executes a script in: a fresh one per call, without network or files. */
export interface CodeEngine {
	/**
	 * Runs `code`, a function body, with `api` as the global `admin` and a
	 * `console.log` that fills `logs`. The returned value comes back as plain
	 * JSON. Call `limits.start()` as the script begins (after any wait for
	 * a sandbox): it sets `limits.deadline` (epoch ms). Throws a CodeError for
	 * a script that throws or runs past the deadline. The deadline is read
	 * live: a host call the limits refuse sets it to 0, and the script must
	 * stop uncatchably.
	 */
	run(
		code: string,
		api: Record<string, HostFunction>,
		limits: ScriptLimits,
	): Promise<{ value: unknown; logs: string[] }>;
}

/** One script's clock: start() begins it; the deadline is epoch ms. */
export interface ScriptLimits {
	deadline: number;
	start(): void;
}

/** A script that failed; `logs` is what it printed before. */
export class CodeError extends Error {
	constructor(
		message: string,
		readonly logs: string[] = [],
	) {
		super(message);
	}
}

/** A tool's refusal inside a script: its message is the tool's JSON answer. */
export class ToolRefusal extends Error {}

/** McpConfig.codemode: the experimental `run` tool. */
export interface CodemodeConfig {
	/** The sandbox, e.g. quickjsEngine() from `@tbtop/admin/quickjs`. */
	engine: CodeEngine;
	/** Wall time of one script, default 20 000 ms. */
	timeoutMs?: number;
	/** Tool calls one script may make, default 500. */
	maxCalls?: number;
}

/** Log lines kept per run, and characters per line: a runaway loop cannot flood the answer. */
export const MAX_LOG_LINES = 200;
export const MAX_LOG_LINE = 2000;

const camel = (name: string) =>
	name.replaceAll(/[_-]([a-z])/g, (_, letter: string) => letter.toUpperCase());

/** The first sentence of a tool description: its one-line summary. */
const summary = (description: string) => {
	const flat = description.replaceAll(/\s+/g, " ").trim();
	const end = flat.search(/\.(\s|$)/);
	return end === -1 ? flat : flat.slice(0, end + 1);
};

type Schema = { type?: unknown; enum?: unknown; items?: unknown };

/** A JSON schema property as a TypeScript type, one level deep. */
function tsType(schema: Schema | undefined): string {
	if (schema === undefined) {
		return "any";
	}
	if (Array.isArray(schema.enum)) {
		return schema.enum.map((value) => JSON.stringify(value)).join(" | ");
	}
	switch (schema.type) {
		case "string":
			return "string";
		case "integer":
		case "number":
			return "number";
		case "boolean":
			return "boolean";
		case "array":
			return `${tsType(schema.items as Schema | undefined)}[]`;
		case "object":
			return "Record<string, any>";
		default:
			return "any";
	}
}

/** `(args: {page: string; table?: string})` from a tool's input schema. */
function signature(schema: Record<string, unknown>): string {
	const properties = (schema.properties ?? {}) as Record<string, Schema>;
	const required = (schema.required ?? []) as string[];
	// Sorted, as every stack lists them, whatever order a schema literal keeps.
	const keys = Object.keys(properties).sort();
	if (keys.length === 0) {
		return "args?: Record<string, any>";
	}
	const fields = keys.map(
		(key) => `${key}${required.includes(key) ? "" : "?"}: ${tsType(properties[key])}`,
	);
	return `args${required.length === 0 ? "?" : ""}: { ${fields.join("; ")} }`;
}

/** The `declare const admin` block the run description carries: one typed function per tool. */
export function declaration(tools: McpTool[]): string {
	const lines = tools.map(
		(tool) =>
			`  /** ${summary(tool.description)} */\n  ${camel(tool.name)}(${signature(tool.inputSchema)}): any;`,
	);
	return `declare const admin: {\n${lines.join("\n")}\n};\ndeclare const console: { log(...v: any[]): void };`;
}

function describe(tools: McpTool[], timeoutMs: number, maxCalls: number): string {
	return `Experimental. Run JavaScript (ES2020 syntax, synchronous) against this admin panel, for work that takes many calls: loops, bulk edits, reading many rows. The tools are functions on \`admin\` taking the tool's arguments and returning its answer; a refusal throws an Error whose message is the tool's JSON answer ({message, errors?}). \`return\` a value to get it back; console.log lines come back too. Fresh sandbox each run, no network or files, and no transaction: each call takes effect as it returns, so when the script stops on an error the earlier calls stay done (the error names how many ran; read the data before retrying). ${timeoutMs / 1000}s and ${maxCalls} calls at most.\n\n${declaration(tools)}\n`;
}

const fromText = (result: ToolResult): unknown => {
	const text = result.content[0]?.text ?? "null";
	try {
		return JSON.parse(text);
	} catch {
		return text;
	}
};

const answerText = (body: Record<string, unknown>, isError = false): ToolResult => ({
	content: [{ type: "text", text: JSON.stringify(body) }],
	...(isError ? { isError: true as const } : {}),
});

/**
 * One script's limits. Running out sets the deadline to 0, which the engine
 * reads live, so a script that catches the refusal still stops.
 */
class Budget {
	calls = 0;
	stopped: string | null = null;
	readonly limits: ScriptLimits;

	constructor(
		readonly timeoutMs: number,
		readonly maxCalls: number,
	) {
		const limits: ScriptLimits = {
			deadline: Date.now() + timeoutMs,
			// Restarts the clock once a sandbox is free; an engine that never calls it keeps
			// the clock started here. A stopped script (deadline 0) stays stopped.
			start: () => {
				if (limits.deadline !== 0) {
					limits.deadline = Date.now() + timeoutMs;
				}
			},
		};
		this.limits = limits;
	}

	/** Counts one call, or throws (and stops the script) past a limit. */
	spend(): void {
		if (this.stopped === null && this.calls >= this.maxCalls) {
			this.stop(`The script made more than ${this.maxCalls} calls.`);
		}
		if (this.stopped === null && Date.now() > this.limits.deadline) {
			this.stop(`The script ran past ${this.timeoutMs / 1000}s.`);
		}
		if (this.stopped !== null) {
			throw new CodeError(this.stopped);
		}
		this.calls++;
	}

	private stop(reason: string): void {
		this.stopped = reason;
		this.limits.deadline = 0;
	}
}

const bag = (input: unknown): Record<string, unknown> =>
	input !== null && typeof input === "object" && !Array.isArray(input)
		? (input as Record<string, unknown>)
		: {};

/** `admin.<camelName>` per tool, each spending one call of the budget. */
function hostApi(tools: McpTool[], budget: Budget): Record<string, HostFunction> {
	const api: Record<string, HostFunction> = {};
	for (const tool of tools) {
		api[camel(tool.name)] = async (input) => {
			budget.spend();
			const result = await tool.call(bag(input));
			if (result.isError) {
				throw new ToolRefusal(result.content[0]?.text ?? "{}");
			}
			return fromText(result);
		};
	}
	return api;
}

async function runScript(code: string, tools: McpTool[], config: CodemodeConfig) {
	const budget = new Budget(config.timeoutMs ?? 20_000, config.maxCalls ?? 500);
	try {
		const { value, logs } = await config.engine.run(
			code,
			hostApi(tools, budget),
			budget.limits,
		);
		if (budget.stopped !== null) {
			throw new CodeError(budget.stopped, logs);
		}
		return answerText({ result: value ?? null, logs, calls: budget.calls });
	} catch (thrown) {
		const { calls } = budget;
		const reason =
			budget.stopped ?? (thrown instanceof Error ? thrown.message : String(thrown));
		return answerText(
			{
				message: `The script stopped after ${calls} call${calls === 1 ? "" : "s"}: ${reason}`,
				logs: thrown instanceof CodeError ? thrown.logs : [],
				calls,
			},
			true,
		);
	}
}

/**
 * The `run` tool over `tools` (the ones this caller may call): each becomes
 * `admin.<camelName>`, answering what the tool itself answers, behind the
 * same auth and the same refusals. Limits: wall time, calls, log lines.
 */
export function runTool(tools: McpTool[], config: CodemodeConfig): McpTool {
	return {
		name: "run",
		description: describe(tools, config.timeoutMs ?? 20_000, config.maxCalls ?? 500),
		inputSchema: {
			type: "object",
			properties: {
				code: {
					type: "string",
					description: "The body of a function: statements, ending with `return ...`.",
				},
			},
			required: ["code"],
		},
		annotations: { readOnlyHint: false, destructiveHint: true },
		call(args) {
			const code = typeof args.code === "string" ? args.code : "";
			if (code.trim() === "") {
				return Promise.resolve(answerText({ message: "Pass the script as `code`." }, true));
			}
			return runScript(code, tools, config);
		},
	};
}
