import { beforeEach, describe, expect, test } from "bun:test";
import { createAdmin, definePage, type InertiaPage, runWithContext } from "../src";
import { normalizeDatetimeInput } from "../src/dsl/datetimeInput";
import { Datetime } from "../src/dsl/fields/temporal";

// With app.timezone = UTC the bug is invisible: every case runs east of UTC.
const timezone = "Europe/Kyiv";

let submitted: Record<string, unknown> | null = null;
let actionForm: Record<string, unknown> | null = null;
/** The stored row, as a host saving `ctx.form` straight to a DATETIME column would hold it. */
let stored: { starts_at: string | null } = { starts_at: null };

const pages = [
	definePage({
		path: "event",
		title: "Event",
		view: (s) =>
			s.stack([
				s
					.form("event", [
						s.datetime("starts_at").nullable(),
						s.repeater("slots").fields([s.datetime("at").nullable()]),
						s.action("save").handle(
							(ctx) => {
								actionForm = ctx.form;
							},
							["form"],
						),
					])
					.record(stored)
					.onSubmit(({ form }) => {
						submitted = form;
						stored = { starts_at: (form.starts_at as string | null) ?? null };
					}),
			]),
	}),
];

const admin = createAdmin({
	allowGuests: true,
	prefix: "/admin",
	pages,
	context: () => ({ timezone }),
});

const post = (path: string, body: unknown) =>
	admin.handle(
		new Request(`http://x/admin/event/${path}`, {
			method: "POST",
			body: JSON.stringify(body),
			headers: { "content-type": "application/json", accept: "application/json" },
		}),
	);

async function page(): Promise<InertiaPage> {
	const res = await admin.handle(
		new Request("http://x/admin/event", { headers: { "x-inertia": "true" } }),
	);
	if (res === null) {
		throw new Error("no response");
	}
	return (await res.json()) as InertiaPage;
}

beforeEach(() => {
	submitted = null;
	actionForm = null;
	stored = { starts_at: null };
});

describe("Datetime input on a non-UTC app", () => {
	test("the instant the user picked reaches the handler as app-timezone wall clock", async () => {
		// 10:00 picked in Europe/Kyiv (UTC+2 in December), as DateTimeForm submits it.
		await post("forms/event", { starts_at: "2026-12-01T08:00:00.000Z" });
		expect(submitted?.starts_at).toBe("2026-12-01 10:00:00");
	});

	test("round-trips: the record ships the same wall clock back to the form", async () => {
		await post("forms/event", { starts_at: "2026-12-01T08:00:00.000Z" });
		const data = (await page()).props.data as { event: { starts_at: string } };
		expect(data.event.starts_at).toBe("2026-12-01 10:00:00");
	});

	test("an in-form action converts the same way, repeater rows included", async () => {
		await post("actions/save", {
			payload: {
				form: {
					starts_at: "2026-07-01T07:30:00.000Z",
					slots: [{ at: "2026-12-01T08:00:00.000Z" }, { at: null }],
				},
			},
		});
		// Summer time: UTC+3.
		expect(actionForm).toEqual({
			starts_at: "2026-07-01 10:30:00",
			slots: [{ at: "2026-12-01 10:00:00" }, { at: null }],
		});
	});

	test("a naive app-local value, an empty one and garbage pass through", () => {
		const children = ["a", "b", "c", "d", "e", "f"].map((name) => new Datetime(name));
		const out = runWithContext({ timezone }, () =>
			normalizeDatetimeInput(
				{
					a: "2026-12-01 10:00:00",
					b: null,
					c: "tomorrow",
					d: "2026-12-01T10:00:00+02:00",
					e: "2026-12-01T08:00:00Z\n",
					f: " 2026-12-01T08:00:00Z",
					other: "2026-12-01T08:00:00.000Z",
				},
				children,
			),
		);
		expect(out).toEqual({
			a: "2026-12-01 10:00:00",
			b: null,
			c: "tomorrow",
			d: "2026-12-01 10:00:00",
			e: "2026-12-01T08:00:00Z\n",
			f: " 2026-12-01T08:00:00Z",
			other: "2026-12-01T08:00:00.000Z",
		});
	});
});
