import { describe, expect, test } from "bun:test";
import { fireEvent, render, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { AppTimeZoneProvider } from "../app/appTimeZone";
import { I18nProvider } from "../i18n/i18n";
import { renderNode } from "../render/structureRenderer";
import { s } from "../structure/structure";
import { wrapForStructure as wrap } from "../structure/testFixtures";
import { DateCell, DateTimeCell, DateTimeForm } from "./dateField";

const ISO = "2026-05-17T14:30:00.000Z";

describe("Datetime field", () => {
	for (const resetValue of [null, "2027-01-02T09:15", "invalid"]) {
		test(`edited datetime follows form data reset to ${resetValue}`, () => {
			function Form() {
				const [value, setFormData] = useState<string | null>(ISO);
				return (
					<>
						<DateTimeForm name="publishedAt" value={value} onChange={setFormData} />
						<button type="button" onClick={() => setFormData(resetValue)}>
							Reset
						</button>
					</>
				);
			}
			const view = render(<Form />);
			const input = view.container.querySelector("input") as HTMLInputElement;
			fireEvent.change(input, { target: { value: "2026-06-18T16:45" } });
			expect(input.value).toBe("2026-06-18T16:45");
			fireEvent.click(view.getByRole("button", { name: "Reset" }));
			expect(input.value).toBe(resetValue === "invalid" ? "" : (resetValue ?? ""));
		});
	}

	test("Datetime form renders an <input type='datetime-local'>", async () => {
		const node = s.form({ query: async () => ({ publishedAt: null }) }, [
			s.datetime({ name: "publishedAt", label: "Published at" }),
		]);
		const Wrap = wrap(() => new Response("{}"));
		const { container, getByTestId } = render(<Wrap>{renderNode(node)}</Wrap>);
		await waitFor(() => expect(getByTestId("form-block")).toBeTruthy());
		const input = container.querySelector('input[type="datetime-local"]');
		expect(input).not.toBeNull();
	});

	test("Datetime form with null initial value renders an empty input", () => {
		const { container } = render(
			<DateTimeForm name="publishedAt" value={null} onChange={() => {}} />,
		);
		const input = container.querySelector('input[type="datetime-local"]') as HTMLInputElement;
		expect(input.value).toBe("");
	});

	test("Datetime form with ISO initial value renders the local-timezone equivalent", () => {
		const { container } = render(
			<DateTimeForm name="publishedAt" value={ISO} onChange={() => {}} />,
		);
		const input = container.querySelector('input[type="datetime-local"]') as HTMLInputElement;
		const expected = (() => {
			const d = new Date(ISO);
			const pad = (n: number) => String(n).padStart(2, "0");
			return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
		})();
		expect(input.value).toBe(expected);
	});

	test("Datetime form typing a value emits an ISO 8601 UTC string through onChange", async () => {
		const captured: (string | null)[] = [];
		const user = userEvent.setup();
		const { container } = render(
			<DateTimeForm
				name="publishedAt"
				value={null}
				onChange={(next) => {
					captured.push(next);
				}}
			/>,
		);
		const input = container.querySelector('input[type="datetime-local"]') as HTMLInputElement;
		await user.type(input, "2026-05-17T17:30");
		const last = captured.at(-1);
		expect(typeof last).toBe("string");
		expect(last && last.endsWith("Z")).toBe(true);
		expect(last && !Number.isNaN(new Date(last).getTime())).toBe(true);
	});
});

describe("DatetimeCell", () => {
	test("DatetimeCell renders date and time in the admin locale inside <time dateTime=ISO>", async () => {
		const { container } = render(
			<I18nProvider locale="uk" languages={{ uk: async () => ({}) }}>
				<DateTimeCell value={ISO} />
			</I18nProvider>,
		);
		const local = new Date(ISO);
		const hhmm = `${String(local.getHours()).padStart(2, "0")}:${String(local.getMinutes()).padStart(2, "0")}`;
		await waitFor(() =>
			expect(container.querySelector("time")?.textContent).toContain(".05.2026"),
		);
		const time = container.querySelector("time");
		expect(time?.getAttribute("dateTime")).toBe(ISO);
		expect(time?.textContent).toContain("2026");
		expect(time?.textContent).toContain(hhmm);
	});

	test("DatetimeCell renders nothing for null", () => {
		const { container } = render(<DateTimeCell value={null} />);
		expect(container.textContent).toBe("");
	});

	test("Datetime form links its helper/error text via aria-describedby", () => {
		const { container } = render(
			<DateTimeForm
				name="publishedAt"
				value={null}
				onChange={() => {}}
				describedBy="publishedAt-error"
			/>,
		);
		const input = container.querySelector('input[type="datetime-local"]');
		expect(input?.getAttribute("aria-describedby")).toBe("publishedAt-error");
	});
});

describe("DateCell", () => {
	test("a Y-m-d value renders that calendar day, not UTC midnight shifted to local", () => {
		const { container } = render(<DateCell value="2026-03-05" />);
		const time = container.querySelector("time");
		expect(time?.getAttribute("dateTime")).toBe("2026-03-05");
		expect(time?.textContent).toBe("3/5/2026");
	});

	test("the day is written in the admin locale, not the browser's", async () => {
		const { container } = render(
			<I18nProvider locale="uk" languages={{ uk: async () => ({}) }}>
				<DateCell value="2026-03-05" />
			</I18nProvider>,
		);
		await waitFor(() =>
			expect(container.querySelector("time")?.textContent).toBe("05.03.2026"),
		);
	});
});

describe("Datetime in the app time zone", () => {
	// Two zones far from each other, so the test means the same on any machine.
	for (const [zone, shown, typed, sent] of [
		["Europe/Kyiv", "2026-12-03T10:12", "2026-07-01T10:00", "2026-07-01T07:00:00.000Z"],
		["America/New_York", "2026-12-03T03:12", "2026-07-01T10:00", "2026-07-01T14:00:00.000Z"],
	] as const) {
		test(`the form shows and reads ${zone}'s wall clock, not the browser's`, async () => {
			const shownView = render(
				<AppTimeZoneProvider timeZone={zone}>
					<DateTimeForm name="at" value="2026-12-03T08:12:00Z" onChange={() => {}} />
				</AppTimeZoneProvider>,
			);
			expect((shownView.container.querySelector("input") as HTMLInputElement).value).toBe(
				shown,
			);
			expect(await typeInZone(zone, typed)).toBe(sent);
		});
	}

	test("a wall clock in a DST gap moves forward by the gap, east and west of UTC", async () => {
		expect(await typeInZone("Europe/Kyiv", "2026-03-29T03:30")).toBe(
			"2026-03-29T01:30:00.000Z",
		);
		expect(await typeInZone("America/New_York", "2026-03-08T02:30")).toBe(
			"2026-03-08T07:30:00.000Z",
		);
	});

	test("a wall clock in a DST overlap is its first occurrence", async () => {
		expect(await typeInZone("Europe/Kyiv", "2026-10-25T03:30")).toBe(
			"2026-10-25T00:30:00.000Z",
		);
		expect(await typeInZone("America/New_York", "2026-11-01T01:30")).toBe(
			"2026-11-01T05:30:00.000Z",
		);
	});

	test("the cell shows the app zone's clock, as the form does", async () => {
		const { container } = render(
			<I18nProvider locale="uk" languages={{ uk: async () => ({}) }}>
				<AppTimeZoneProvider timeZone="America/New_York">
					<DateTimeCell value="2026-12-03T08:12:00Z" />
				</AppTimeZoneProvider>
			</I18nProvider>,
		);
		await waitFor(() =>
			expect(container.querySelector("time")?.textContent).toContain("03:12"),
		);
		expect(container.querySelector("time")?.textContent).toContain("03.12.2026");
	});

	test("an unknown zone name falls back to the browser's zone", () => {
		const { container } = render(
			<AppTimeZoneProvider timeZone="Mars/Base">
				<DateTimeForm name="at" value={ISO} onChange={() => {}} />
			</AppTimeZoneProvider>,
		);
		const d = new Date(ISO);
		const pad = (n: number) => String(n).padStart(2, "0");
		expect((container.querySelector("input") as HTMLInputElement).value).toBe(
			`${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`,
		);
	});
});

async function typeInZone(zone: string, typed: string): Promise<string | null | undefined> {
	const captured: (string | null)[] = [];
	const user = userEvent.setup();
	const { container } = render(
		<AppTimeZoneProvider timeZone={zone}>
			<DateTimeForm name="at" value={null} onChange={(next) => captured.push(next)} />
		</AppTimeZoneProvider>,
	);
	await user.type(container.querySelector("input") as HTMLInputElement, typed);
	return captured.at(-1);
}
