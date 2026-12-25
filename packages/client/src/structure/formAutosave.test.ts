import { afterEach, beforeEach, describe, expect, jest, test } from "bun:test";
import { readAutosaveSpec } from "../inertia/bindAutosave";
import {
	AutosaveEngine,
	AutosaveNetworkError,
	type AutosaveStatus,
	isRetryable,
} from "./formAutosave";

type Bag = Record<string, unknown>;

interface Harness {
	engine: AutosaveEngine;
	posts: Bag[];
	statuses: AutosaveStatus[];
	stops: (string | undefined)[];
	commits: { saved: Bag; submitted: Bag }[];
	state: { data: Bag; dirty: boolean };
	answer: (fn: (data: Bag) => Promise<unknown>) => void;
}

function harness(): Harness {
	let respond: (data: Bag) => Promise<unknown> = () => Promise.resolve({ effects: [] });
	const h: Omit<Harness, "engine"> = {
		posts: [],
		statuses: [],
		stops: [],
		commits: [],
		state: { data: { title: "a", lock_version: 1 }, dirty: false },
		answer: (fn) => {
			respond = fn;
		},
	};
	const engine: AutosaveEngine = new AutosaveEngine(
		{ idleMs: 10_000, maxMs: 60_000 },
		{
			read: () => h.state,
			post: (data) => {
				h.posts.push(data);
				return respond(data);
			},
			writable: (key) => key === "lock_version",
			commit: (saved, submitted) => h.commits.push({ saved, submitted }),
			onStatus: (s) => h.statuses.push(s),
			onStop: (m) => h.stops.push(m),
			now: () => new Date("2026-12-25T12:41:00Z"),
		},
	);
	return Object.assign(h, { engine }) as Harness;
}

function type(h: Harness, title: string): void {
	h.state = { data: { ...h.state.data, title }, dirty: true };
	h.engine.changed();
}

async function flush(): Promise<void> {
	for (let i = 0; i < 5; i++) {
		await Promise.resolve();
	}
}

beforeEach(() => {
	jest.useFakeTimers();
});

afterEach(() => {
	jest.useRealTimers();
});

describe("AutosaveEngine timing", () => {
	test("saves once the form is idle, not while clean", () => {
		const h = harness();
		h.engine.changed();
		jest.advanceTimersByTime(20_000);
		expect(h.posts).toHaveLength(0);

		type(h, "ab");
		jest.advanceTimersByTime(9_999);
		expect(h.posts).toHaveLength(0);
		jest.advanceTimersByTime(1);
		expect(h.posts).toEqual([{ title: "ab", lock_version: 1 }]);
	});

	test("saves at the max interval while the user keeps typing", () => {
		const h = harness();
		for (let s = 0; s < 59; s += 5) {
			type(h, `t${s}`);
			jest.advanceTimersByTime(5_000);
		}
		expect(h.posts).toHaveLength(1);
	});

	test("one request at a time; a save due meanwhile runs right after", async () => {
		const h = harness();
		let release: (v: unknown) => void = () => {};
		h.answer(() => new Promise((r) => (release = r)));
		type(h, "one");
		jest.advanceTimersByTime(10_000);
		type(h, "two");
		jest.advanceTimersByTime(10_000);
		expect(h.posts).toHaveLength(1);

		h.answer(() => Promise.resolve({ effects: [] }));
		release({ effects: [] });
		await flush();
		expect(h.posts.map((p) => p.title)).toEqual(["one", "two"]);
	});
});

describe("AutosaveEngine answers", () => {
	test("writes back only values no field renders, and reports the save", async () => {
		const h = harness();
		h.answer(() =>
			Promise.resolve({
				effects: [
					{ kind: "setFormData", data: { lock_version: 2, title: "server" } },
					{ kind: "notify", message: "Saved" },
					{ kind: "redirect", href: "/admin/pages/1" },
				],
			}),
		);
		type(h, "mine");
		jest.advanceTimersByTime(10_000);
		await flush();
		expect(h.commits).toEqual([
			{
				saved: { title: "mine", lock_version: 2 },
				submitted: { title: "mine", lock_version: 1 },
			},
		]);
		expect(h.statuses.at(-1)).toEqual({
			state: "saved",
			savedAt: new Date("2026-12-25T12:41:00Z"),
		});
	});

	test("retries a lost connection with backoff", async () => {
		const h = harness();
		h.answer(() => Promise.reject(new AutosaveNetworkError("Failed to fetch")));
		type(h, "x");
		jest.advanceTimersByTime(10_000);
		await flush();
		expect(h.posts).toHaveLength(1);
		jest.advanceTimersByTime(5_000);
		await flush();
		expect(h.posts).toHaveLength(2);
		jest.advanceTimersByTime(9_999);
		await flush();
		expect(h.posts).toHaveLength(2);
		h.answer(() => Promise.resolve({ effects: [] }));
		jest.advanceTimersByTime(1);
		await flush();
		expect(h.posts).toHaveLength(3);
		expect(h.stops).toHaveLength(0);
		expect(h.commits).toHaveLength(1);
	});

	test("stops on a server refusal and says so once", async () => {
		const h = harness();
		h.answer(() => Promise.reject({ status: 409, message: "Someone else saved this page." }));
		type(h, "x");
		jest.advanceTimersByTime(10_000);
		await flush();
		type(h, "xy");
		jest.advanceTimersByTime(120_000);
		await flush();
		expect(h.posts).toHaveLength(1);
		expect(h.stops).toEqual(["Someone else saved this page."]);
	});

	test("a haltModal answer is a refusal", async () => {
		const h = harness();
		h.answer(() => Promise.resolve({ effects: [{ kind: "haltModal", message: "Locked." }] }));
		type(h, "x");
		jest.advanceTimersByTime(10_000);
		await flush();
		expect(h.stops).toEqual(["Locked."]);
		expect(h.commits).toHaveLength(0);
	});

	test("a stop ends once the form is clean again", async () => {
		const h = harness();
		h.answer(() => Promise.reject({ status: 403, message: "No." }));
		type(h, "x");
		jest.advanceTimersByTime(10_000);
		await flush();
		h.state = { ...h.state, dirty: false };
		h.engine.changed();
		h.answer(() => Promise.resolve({ effects: [] }));
		type(h, "y");
		jest.advanceTimersByTime(10_000);
		expect(h.posts).toHaveLength(2);
	});
});

test("a synchronous throw while posting stops autosave instead of escaping", async () => {
	const h = harness();
	h.answer(() => {
		throw new TypeError("serializer broke");
	});
	type(h, "x");
	jest.advanceTimersByTime(10_000);
	await flush();
	expect(h.stops).toEqual(["serializer broke"]);
	expect(h.statuses.at(-1)).toEqual({ state: "stopped" });
});

describe("AutosaveEngine and a manual save", () => {
	test("settle waits for the running save, hands over what it wrote, and holds", async () => {
		const h = harness();
		let release: (v: unknown) => void = () => {};
		h.answer(() => new Promise((r) => (release = r)));
		type(h, "x");
		jest.advanceTimersByTime(10_000);

		let written: Bag | undefined;
		void h.engine.settle().then((w) => (written = w));
		release({ effects: [{ kind: "setFormData", data: { lock_version: 7 } }] });
		await flush();
		expect(written).toEqual({ lock_version: 7 });

		type(h, "xy");
		jest.advanceTimersByTime(120_000);
		expect(h.posts).toHaveLength(1);

		h.engine.release();
		jest.advanceTimersByTime(10_000);
		expect(h.posts).toHaveLength(2);
	});

	test("settle stops waiting for a stalled save after 15 s", async () => {
		const h = harness();
		h.answer(() => new Promise(() => {}));
		type(h, "x");
		jest.advanceTimersByTime(10_000);
		let written: Bag | undefined;
		void h.engine.settle().then((w) => (written = w));
		await flush();
		expect(written).toBeUndefined();
		jest.advanceTimersByTime(15_000);
		await flush();
		expect(written).toEqual({});
	});

	test("settle with nothing running resolves empty and cancels the pending save", async () => {
		const h = harness();
		type(h, "x");
		expect(await h.engine.settle()).toEqual({});
		jest.advanceTimersByTime(120_000);
		expect(h.posts).toHaveLength(0);
	});
});

describe("autosave helpers", () => {
	test("isRetryable: no status or a try-later status", () => {
		expect(isRetryable(new AutosaveNetworkError("Failed to fetch"))).toBe(true);
		expect(isRetryable(new TypeError("x is undefined"))).toBe(false);
		expect(isRetryable({ status: 503 })).toBe(true);
		expect(isRetryable({ status: 409 })).toBe(false);
		expect(isRetryable({ status: 422 })).toBe(false);
		expect(isRetryable({ status: 500 })).toBe(false);
		expect(isRetryable(new Error("bug"))).toBe(false);
		expect(isRetryable({ response: { status: 503 } })).toBe(false);
	});

	test("readAutosaveSpec", () => {
		expect(readAutosaveSpec(undefined)).toBeNull();
		expect(readAutosaveSpec({ action: "" })).toBeNull();
		expect(readAutosaveSpec({ action: "save" })).toEqual({ action: "save", idle: 10, max: 60 });
		expect(readAutosaveSpec({ action: "save", idle: 30, max: 5 })).toEqual({
			action: "save",
			idle: 30,
			max: 30,
		});
	});
});
