/**
 * Laravel's RateLimiter: attempts per key within a decay window. The auth
 * pages throttle sign-ins, reset links and codes through it. A host with more
 * than one server passes a shared store (Redis, a database, a Durable Object).
 */
export interface RateLimiter {
	/** Counts one attempt and returns the count in the current window, this one included. */
	hit(key: string, decaySeconds: number): number | Promise<number>;
	/** The attempts counted in the current window (0 once it has passed). */
	attempts(key: string): number | Promise<number>;
	/** Seconds until the window resets (0 when nothing is counted). */
	availableIn(key: string): number | Promise<number>;
	clear(key: string): void | Promise<void>;
}

interface Window {
	count: number;
	resetAt: number;
}

/** Drops every window that has passed, so keys that never come back don't pile up. */
function sweep(windows: Map<string, Window>, now: number): void {
	for (const [key, window] of windows) {
		if (window.resetAt <= now) {
			windows.delete(key);
		}
	}
}

/** One process's limiter: enough for one server and for tests. */
export function memoryRateLimiter(): RateLimiter {
	const windows = new Map<string, Window>();
	let sweptAt = Date.now();
	const live = (key: string): Window | undefined => {
		const window = windows.get(key);
		if (window !== undefined && window.resetAt <= Date.now()) {
			windows.delete(key);
			return undefined;
		}
		return window;
	};
	return {
		hit(key, decaySeconds) {
			if (Date.now() - sweptAt >= 60_000) {
				sweptAt = Date.now();
				sweep(windows, sweptAt);
			}
			const window = live(key) ?? { count: 0, resetAt: Date.now() + decaySeconds * 1000 };
			window.count += 1;
			windows.set(key, window);
			return window.count;
		},
		attempts: (key) => live(key)?.count ?? 0,
		availableIn(key) {
			const window = live(key);
			return window === undefined
				? 0
				: Math.max(1, Math.ceil((window.resetAt - Date.now()) / 1000));
		},
		clear(key) {
			windows.delete(key);
		},
	};
}

/** RateLimiter::tooManyAttempts(). */
export async function tooManyAttempts(
	limiter: RateLimiter,
	key: string,
	max: number,
): Promise<boolean> {
	return (await limiter.attempts(key)) >= max;
}
