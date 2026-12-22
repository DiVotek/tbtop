import type { ScriptLimits } from "./codemode";

/** A script that failed; `logs` is what it printed before. */
export class CodeError extends Error {
	constructor(
		message: string,
		readonly logs: string[] = [],
	) {
		super(message);
	}
}

/**
 * One script's limits. Running out sets the deadline to 0, which the engine
 * reads live, so a script that catches the refusal still stops.
 */
export class Budget {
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

	/**
	 * `call`, or a stop once the clock runs out first: a tool that never settles must not
	 * hold the sandbox past the deadline (the call itself runs on, unseen).
	 */
	async race<T>(call: Promise<T>): Promise<T> {
		let timer: ReturnType<typeof setTimeout> | undefined;
		const late = new Promise<never>((_, reject) => {
			timer = setTimeout(
				() => {
					this.stop(
						`The script ran past ${this.timeoutMs / 1000}s while its last call was still running; that call may still complete.`,
					);
					reject(new CodeError(this.stopped ?? ""));
				},
				Math.max(0, this.limits.deadline - Date.now()),
			);
		});
		try {
			return await Promise.race([call, late]);
		} finally {
			clearTimeout(timer);
		}
	}

	private stop(reason: string): void {
		this.stopped = reason;
		this.limits.deadline = 0;
	}
}
