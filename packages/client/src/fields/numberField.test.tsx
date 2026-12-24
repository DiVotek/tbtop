import { describe, expect, test } from "bun:test";
import { render, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { DensityContext } from "../app/densityContext";
import { renderNode } from "../render/structureRenderer";
import { s } from "../structure/structure";
import { wrapForStructure as wrap } from "../structure/testFixtures";
import { NumberCell, NumberForm } from "./numberField";

function NumberHarness({ initial }: { initial: number | string | null }) {
	const [value, setValue] = useState<number | string | null>(initial);
	return (
		<>
			<NumberForm name="amount" value={value as number | null} onChange={setValue} />
			<button type="button" onClick={() => setValue(initial)}>
				reset
			</button>
		</>
	);
}

describe("Number field", () => {
	test("Number placeholder reaches the rendered input", async () => {
		const node = s.form({ query: async () => ({ rating: null }) }, [
			s.number({ name: "rating", placeholder: "0-10" }),
		]);
		const Wrap = wrap(() => new Response("{}"));
		const { container, getByTestId } = render(<Wrap>{renderNode(node)}</Wrap>);
		await waitFor(() => expect(getByTestId("form-block")).toBeTruthy());
		const input = container.querySelector("input[name=rating]");
		expect(input?.getAttribute("placeholder")).toBe("0-10");
	});

	test("Number renders no placeholder attribute when option is unset", () => {
		const { container } = render(<NumberForm name="rating" value={null} onChange={() => {}} />);
		const input = container.querySelector("input[name=rating]");
		expect(input?.hasAttribute("placeholder")).toBe(false);
	});

	test("NumberCell renders the numeric value", () => {
		const { container } = render(<NumberCell value={42} />);
		expect(container.textContent).toBe("42");
	});

	test("NumberCell renders nothing for null value", () => {
		const { container } = render(<NumberCell value={null} />);
		expect(container.textContent).toBe("");
	});

	test("renders a numeric string value (Laravel decimal cast) instead of blanking the input", () => {
		const { container } = render(
			<NumberForm name="price" value={"1234.50" as unknown as number} onChange={() => {}} />,
		);
		const input = container.querySelector("input[name=price]") as HTMLInputElement;
		expect(input.value).toBe("1234.50");
	});

	test("a value prop change (e.g. rollback after a rejected save) updates the displayed input", async () => {
		const user = userEvent.setup();
		const { container, getByRole } = render(<NumberHarness initial={10} />);
		const input = container.querySelector("input[name=amount]") as HTMLInputElement;
		expect(input.value).toBe("10");

		// user types a new value that never gets confirmed by the server
		await user.clear(input);
		await user.type(input, "999");
		expect(input.value).toBe("999");

		// simulate a rejected save: parent rolls `value` back to the confirmed value
		await user.click(getByRole("button", { name: "reset" }));
		expect(input.value).toBe("10");
	});
});

test("inputMode defaults to decimal and an explicit mode wins", () => {
	const { getByRole, rerender } = render(
		<NumberForm
			name="qty"
			value={null}
			onChange={() => {}}
			options={{ inputMode: "numeric" }}
		/>,
	);
	expect(getByRole("textbox").getAttribute("inputmode")).toBe("numeric");

	rerender(<NumberForm name="qty" value={null} onChange={() => {}} />);
	expect(getByRole("textbox").getAttribute("inputmode")).toBe("decimal");
});

function Recorder({ initial = null, step }: { initial?: number | null; step?: number | "any" }) {
	const [value, setValue] = useState<number | null>(initial);
	return (
		<>
			<NumberForm name="price" value={value} onChange={setValue} options={{ step }} />
			<output data-testid="sent">{JSON.stringify(value)}</output>
		</>
	);
}

describe("Number field decimal comma", () => {
	test("a typed decimal comma stays a decimal: 12,5 sends 12.5", async () => {
		const user = userEvent.setup();
		const { getByRole, getByTestId } = render(<Recorder />);
		const input = getByRole("textbox") as HTMLInputElement;
		await user.type(input, "12,5");
		expect(input.value).toBe("12,5");
		expect(getByTestId("sent").textContent).toBe("12.5");
		await user.tab();
		expect(input.value).toBe("12.5");
	});

	test("a grouped price with a decimal comma: 1 299,00 sends 1299", async () => {
		// Under happy-dom only typing reaches React's onChange (paste and clear
		// do not), so the paste path is checked in a real browser.
		const user = userEvent.setup();
		const { getByRole, getByTestId } = render(<Recorder />);
		const input = getByRole("textbox") as HTMLInputElement;
		await user.type(input, "1 299,00");
		expect(getByTestId("sent").textContent).toBe("1299");
		await user.tab();
		expect(input.value).toBe("1299.00");
	});

	test("letters are not accepted", async () => {
		const user = userEvent.setup();
		const { getByRole, getByTestId } = render(<Recorder initial={5} />);
		const input = getByRole("textbox") as HTMLInputElement;
		await user.type(input, "x");
		expect(input.value).toBe("5");
		expect(getByTestId("sent").textContent).toBe("5");
	});

	test("clearing the field sends null", async () => {
		const user = userEvent.setup();
		const { getByRole, getByTestId } = render(<Recorder initial={5} />);
		await user.type(getByRole("textbox"), "{Backspace}");
		expect(getByTestId("sent").textContent).toBe("null");
	});
});

describe("Number field stepping", () => {
	test("is a text input, so the mouse wheel cannot step it", () => {
		const { getByRole } = render(<Recorder initial={5} />);
		expect(getByRole("textbox").getAttribute("type")).toBe("text");
	});

	test("ArrowUp / ArrowDown step by the field's step", async () => {
		const user = userEvent.setup();
		const { getByRole, getByTestId } = render(<Recorder initial={0.1} step={0.1} />);
		const input = getByRole("textbox") as HTMLInputElement;
		await user.click(input);
		await user.keyboard("{ArrowUp}{ArrowUp}");
		expect(input.value).toBe("0.3");
		expect(getByTestId("sent").textContent).toBe("0.3");
		await user.keyboard("{ArrowDown}");
		expect(getByTestId("sent").textContent).toBe("0.2");
	});
});

test("compact density pins an affixed group to the compact control height", () => {
	const prefix = { kind: "displayText", options: { content: "$" }, meta: {} };
	const field = <NumberForm name="price" value={null} onChange={() => {}} options={{ prefix }} />;
	const { container, rerender } = render(field);
	const group = () => container.querySelector('[data-slot="input-group"]');
	expect(group()?.className).not.toContain("h-[var(--control-h-sm,2rem)]");

	rerender(<DensityContext.Provider value="compact">{field}</DensityContext.Provider>);
	// The plain Input carries the same class in compact density, so both line up.
	expect(group()?.className).toContain("h-[var(--control-h-sm,2rem)]");
	expect(container.querySelector("input")?.className).toContain("h-[var(--control-h-sm,2rem)]");
});

describe("Number field text it cannot read", () => {
	test("goes out as typed, so the numeric check flags it instead of sending null", async () => {
		const user = userEvent.setup();
		const sent: unknown[] = [];
		const { getByRole } = render(
			<NumberForm name="price" value={null} onChange={(v) => sent.push(v)} />,
		);
		await user.type(getByRole("textbox"), "1 2");
		expect(sent.at(-1)).toBe("1 2");
		expect((getByRole("textbox") as HTMLInputElement).value).toBe("1 2");
	});
});

describe("Number field signed()", () => {
	function withPointer(coarse: boolean, run: () => Promise<void>) {
		const original = window.matchMedia;
		window.matchMedia = ((query: string) => ({
			matches: coarse && query === "(pointer: coarse)",
			media: query,
			addEventListener: () => {},
			removeEventListener: () => {},
		})) as unknown as typeof window.matchMedia;
		return run().finally(() => {
			window.matchMedia = original;
		});
	}

	test("a touch device gets a ± toggle that flips the sign", () =>
		withPointer(true, async () => {
			const user = userEvent.setup();
			const { findByRole, getByTestId } = render(<SignedRecorder initial={12.5} />);
			const toggle = await findByRole("button", { name: "Toggle minus sign" });
			await user.click(toggle);
			expect(getByTestId("sent").textContent).toBe("-12.5");
			await user.click(toggle);
			expect(getByTestId("sent").textContent).toBe("12.5");
		}));

	test("a mouse-and-keyboard device gets no toggle", () =>
		withPointer(false, async () => {
			const { queryByRole } = render(<SignedRecorder initial={1} />);
			await waitFor(() => expect(queryByRole("button")).toBeNull());
		}));
});

function SignedRecorder({ initial }: { initial: number }) {
	const [value, setValue] = useState<number | null>(initial);
	return (
		<>
			<NumberForm name="delta" value={value} onChange={setValue} options={{ signed: true }} />
			<output data-testid="sent">{JSON.stringify(value)}</output>
		</>
	);
}
