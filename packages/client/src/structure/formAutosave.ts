import { readEffects, type ServerEffect } from "../inertia/effects";
import { isBag } from "../lib/isBag";

type Bag = Record<string, unknown>;

/** The form's `autosave` option as the server writes it (seconds). */
export interface AutosaveSpec {
	/** The page action the autosave runs: a server action that needs the form. */
	action: string;
	/** Seconds without a change before a save. */
	idle: number;
	/** Seconds at most between saves while the user keeps typing. */
	max: number;
}

export type AutosaveState = "idle" | "saving" | "saved" | "stopped";

export interface AutosaveStatus {
	state: AutosaveState;
	/** When the last autosave landed. */
	savedAt?: Date;
}

export interface AutosaveEngineDeps {
	/** Current form data and whether it differs from the saved baseline. */
	read: () => { data: Bag; dirty: boolean };
	/** Posts the data to the autosave action; resolves with the answer's body. */
	post: (data: Bag) => Promise<unknown>;
	/** Answer keys the autosave may write back: values no field renders (a lock version). */
	writable: (key: string) => boolean;
	/** The new baseline (`saved`) for what was posted (`submitted`), keeping later edits. */
	commit: (saved: Bag, submitted: Bag) => void;
	onStatus: (status: AutosaveStatus) => void;
	/** The server refused: autosave stops until the form is clean again. */
	onStop: (message: string | undefined) => void;
	now?: () => Date;
}

const RETRY_STATUSES = new Set([408, 425, 429, 502, 503, 504]);
const RETRY_FIRST_MS = 5_000;
const RETRY_CAP_MS = 60_000;
/** The longest a manual save waits for a running autosave. */
const SETTLE_WAIT_MS = 15_000;

/**
 * The autosave timing and request loop for one form, kept out of React so the
 * rules read in one place:
 *
 *  - a save runs `idle` after the last change, and at least every `max` while
 *    the user keeps typing;
 *  - one request at a time; a save due meanwhile runs right after it;
 *  - a lost connection or a busy server (408/425/429/502/503/504) is retried
 *    with backoff; any other refusal (conflict, forbidden, validation, a
 *    haltModal effect) stops autosave and is reported once;
 *  - the answer may only write back values no field renders (setFormData on
 *    them); every other effect is ignored, so no toast, redirect or reload.
 */
export class AutosaveEngine {
	private idleTimer: ReturnType<typeof setTimeout> | undefined;
	private maxTimer: ReturnType<typeof setTimeout> | undefined;
	private retryTimer: ReturnType<typeof setTimeout> | undefined;
	private inflight: Promise<void> | null = null;
	private due = false;
	private stopped = false;
	private disposed = false;
	private retries = 0;
	private written: Bag = {};
	/** A manual save is running: no autosave until release(). */
	private held = false;

	constructor(
		private readonly spec: { idleMs: number; maxMs: number },
		private readonly deps: AutosaveEngineDeps,
	) {}

	/** Call on every data change. */
	changed(): void {
		if (this.disposed) {
			return;
		}
		const { dirty } = this.deps.read();
		if (!dirty) {
			// Clean again (a manual save, the edits undone): a stop is over.
			this.clearTimers();
			this.stopped = false;
			return;
		}
		if (this.stopped || this.held || this.retryTimer !== undefined) {
			return;
		}
		clearTimeout(this.idleTimer);
		this.idleTimer = setTimeout(() => this.fire(), this.spec.idleMs);
		if (this.maxTimer === undefined) {
			this.maxTimer = setTimeout(() => this.fire(), this.spec.maxMs);
		}
	}

	/**
	 * Cancels a pending save and waits for a running one, so a manual save goes
	 * next. Resolves with what that save wrote back (a new lock version): the
	 * caller's data snapshot predates it. Autosave holds until release().
	 */
	settle(): Promise<Bag> {
		this.held = true;
		this.clearTimers();
		this.due = false;
		const running = this.inflight;
		// The manual save owns the status from here: no stale "Saved at".
		const handOver = (written: Bag): Bag => {
			if (!this.stopped) {
				this.deps.onStatus({ state: "idle" });
			}
			return written;
		};
		if (!running) {
			return Promise.resolve(handOver({}));
		}
		// A stalled request must not block Save: after SETTLE_WAIT_MS the manual
		// save goes ahead with its own data (at worst the server refuses a stale
		// lock version, which it reports).
		let timer: ReturnType<typeof setTimeout> | undefined;
		const timeout = new Promise<Bag>((resolve) => {
			timer = setTimeout(() => resolve({}), SETTLE_WAIT_MS);
		});
		return Promise.race([running.then(() => this.written), timeout]).then((written) => {
			clearTimeout(timer);
			return handOver(written);
		});
	}

	/** The manual save is over (saved or not): edits left unsaved autosave again. */
	release(): void {
		this.held = false;
		this.changed();
	}

	dispose(): void {
		this.disposed = true;
		this.clearTimers();
	}

	private fire(): void {
		this.clearTimers();
		if (this.disposed || this.stopped || this.held) {
			return;
		}
		if (this.inflight) {
			this.due = true;
			return;
		}
		const { data, dirty } = this.deps.read();
		if (!dirty) {
			return;
		}
		this.deps.onStatus({ state: "saving" });
		this.written = {};
		this.inflight = attempt(() => this.deps.post(data))
			.then(
				(body) => this.landed(data, body),
				(err: unknown) => this.failed(err),
			)
			.finally(() => {
				this.inflight = null;
				this.afterRequest();
			});
	}

	private afterRequest(): void {
		if (this.disposed || this.stopped || this.held || this.retryTimer !== undefined) {
			return;
		}
		if (this.due) {
			this.due = false;
			this.fire();
			return;
		}
		this.changed();
	}

	private landed(submitted: Bag, body: unknown): void {
		if (this.disposed) {
			return;
		}
		const effects = readEffects(isBag(body) ? body.effects : undefined);
		const halt = effects.find((e) => e.kind === "haltModal");
		if (halt) {
			this.stop(halt.message);
			return;
		}
		this.retries = 0;
		this.written = this.writeBack(effects);
		this.deps.commit({ ...submitted, ...this.written }, submitted);
		this.deps.onStatus({ state: "saved", savedAt: (this.deps.now ?? (() => new Date()))() });
	}

	private writeBack(effects: ServerEffect[]): Bag {
		const entries = effects
			.filter((effect) => effect.kind === "setFormData")
			.flatMap((effect) => Object.entries(effect.data ?? {}))
			.filter(([key]) => this.deps.writable(key));
		return Object.fromEntries(entries);
	}

	private failed(err: unknown): void {
		if (this.disposed) {
			return;
		}
		if (!isRetryable(err)) {
			this.stop(errorMessage(err));
			return;
		}
		const delay = Math.min(RETRY_FIRST_MS * 2 ** this.retries, RETRY_CAP_MS);
		this.retries += 1;
		this.deps.onStatus({ state: "idle" });
		this.retryTimer = setTimeout(() => {
			this.retryTimer = undefined;
			this.fire();
		}, delay);
	}

	private stop(message: string | undefined): void {
		this.stopped = true;
		this.retries = 0;
		this.clearTimers();
		this.deps.onStatus({ state: "stopped" });
		this.deps.onStop(message);
	}

	private clearTimers(): void {
		clearTimeout(this.idleTimer);
		clearTimeout(this.maxTimer);
		clearTimeout(this.retryTimer);
		this.idleTimer = undefined;
		this.maxTimer = undefined;
		this.retryTimer = undefined;
	}
}

/** A request that never reached the server (offline, DNS, reset): retried. */
export class AutosaveNetworkError extends Error {}

/**
 * A lost connection or a "try again later" status. The admin client rejects
 * with `{status, message}` for every HTTP error, and the post wraps fetch's own
 * failure in AutosaveNetworkError; anything else (a bug) stops autosave
 * instead of looping.
 */
export function isRetryable(err: unknown): boolean {
	if (err instanceof AutosaveNetworkError) {
		return true;
	}
	const status = isBag(err) ? err.status : undefined;
	return typeof status === "number" && RETRY_STATUSES.has(status);
}

/** A synchronous throw (a field's serializer) becomes a rejection, so it reaches failed(). */
function attempt<T>(run: () => Promise<T>): Promise<T> {
	try {
		return run();
	} catch (err: unknown) {
		return Promise.reject(err);
	}
}

function errorMessage(err: unknown): string | undefined {
	const message = isBag(err) ? err.message : undefined;
	return typeof message === "string" && message.trim() !== "" ? message : undefined;
}
