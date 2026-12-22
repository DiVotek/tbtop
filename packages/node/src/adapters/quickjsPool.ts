import type { QuickJSAsyncWASMModule } from "quickjs-emscripten";
import { CodeError } from "../server/mcp/budget";

type Factory = () => Promise<QuickJSAsyncWASMModule>;

const BUSY = "The server is busy: no sandbox came free in time.";

/**
 * Asyncify modules, reused: a module holds one suspended host call at a
 * time, so each running script takes a module of its own and gives it back.
 * The pool grows to the number of scripts running at once.
 */
export class ModulePool {
	private readonly idle: QuickJSAsyncWASMModule[] = [];
	/**
	 * Each takes a module given back (null: a slot came free, make one), or,
	 * past its wait, answers false and leaves it.
	 */
	private readonly waiting: ((module: QuickJSAsyncWASMModule | null) => boolean)[] = [];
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
				this.waiting.shift()?.(null);
				throw error;
			});
		}
		return new Promise((resolve, reject) => {
			const waiter = (module: QuickJSAsyncWASMModule | null) => {
				clearTimeout(timer);
				if (Date.now() > waitUntil) {
					reject(new CodeError(BUSY));
					return false;
				}
				resolve(module ?? this.take(waitUntil));
				return true;
			};
			const timer = setTimeout(
				() => {
					this.waiting.splice(this.waiting.indexOf(waiter), 1);
					reject(new CodeError(BUSY));
				},
				Math.max(0, waitUntil - Date.now()),
			);
			this.waiting.push(waiter);
		});
	}

	private give(module: QuickJSAsyncWASMModule): void {
		for (let next = this.waiting.shift(); next !== undefined; next = this.waiting.shift()) {
			if (next(module)) {
				return;
			}
		}
		this.idle.push(module);
	}
}

/** A given module serves one script at a time; the next waits its turn. */
class SingleModule {
	private queue: Promise<unknown> = Promise.resolve();

	constructor(private readonly module: QuickJSAsyncWASMModule) {}

	/** Runs `work` after the scripts ahead of it; waiting for its turn ends at `waitUntil`. */
	use<T>(work: (module: QuickJSAsyncWASMModule) => Promise<T>, waitUntil: number): Promise<T> {
		let timer: ReturnType<typeof setTimeout> | undefined;
		const busy = new Promise<never>((_, reject) => {
			timer = setTimeout(() => reject(new CodeError(BUSY)), waitUntil - Date.now());
		});
		// A computing script blocks timers, so the turn checks the clock too.
		const turn = this.queue.then(() => {
			clearTimeout(timer);
			return Date.now() > waitUntil ? Promise.reject(new CodeError(BUSY)) : work(this.module);
		});
		this.queue = turn.then(
			() => null,
			() => null,
		);
		return Promise.race([turn, busy]);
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

export function poolOf(
	given: QuickJSAsyncWASMModule | Factory | undefined,
): ModulePool | SingleModule {
	if (given === undefined) {
		return defaultPool();
	}
	return typeof given === "function" ? new ModulePool(given) : new SingleModule(given);
}
