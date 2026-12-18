import { describe, expect, mock, test } from "bun:test";
import { render, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { ensureBuiltinsRegistered } from "../render/registerBuiltins";
import { wrapForStructure as wrap } from "../structure/testFixtures";
import { RepeaterForm } from "./repeaterField";

ensureBuiltinsRegistered();

type Item = Record<string, unknown>;
type SubField = { kind: string; name: string; options: Record<string, unknown>; meta: object };

interface HarnessProps {
	initial: Item[] | null;
	options: {
		fields: SubField[];
		collapsible?: boolean;
		summary?: string;
	};
	onEmit?: (v: Item[] | null) => void;
}

function Harness({ initial, options, onEmit }: HarnessProps) {
	const [value, setValue] = useState<Item[] | null>(initial);
	return (
		<RepeaterForm
			name="items"
			value={value}
			onChange={(next) => {
				setValue(next);
				onEmit?.(next);
			}}
			options={options as unknown as HarnessProps["options"]}
		/>
	);
}

const labelField: SubField = { kind: "text", name: "label", options: {}, meta: {} };

function repeaterSubField(name: string, fields: SubField[]): SubField {
	return { kind: "repeater", name, options: { fields }, meta: {} };
}

describe("collapsible repeater", () => {
	test("collapses each row to a summary title from the summary field", () => {
		const { getByText, queryByRole } = render(
			<Harness
				initial={[{ label: "Home" }, { label: "About" }]}
				options={{ fields: [labelField], collapsible: true, summary: "label" }}
			/>,
		);
		expect(getByText("Home")).toBeTruthy();
		expect(getByText("About")).toBeTruthy();
		// collapsed → no sub-field inputs rendered yet
		expect(queryByRole("textbox")).toBeNull();
	});

	test("falls back to 'Untitled' when the summary field is empty", () => {
		const { getByText } = render(
			<Harness
				initial={[{ label: "" }]}
				options={{ fields: [labelField], collapsible: true, summary: "label" }}
			/>,
		);
		expect(getByText("Untitled")).toBeTruthy();
	});

	test("clicking the summary reveals the edit form", async () => {
		const user = userEvent.setup();
		const { getByText, queryByRole, getByRole } = render(
			<Harness
				initial={[{ label: "Home" }]}
				options={{ fields: [labelField], collapsible: true, summary: "label" }}
			/>,
		);
		expect(queryByRole("textbox")).toBeNull();
		await user.click(getByText("Home"));
		expect(getByRole("textbox")).toBeTruthy();
	});

	test("editing a revealed sub-field emits the new value", async () => {
		const user = userEvent.setup();
		const emits: (Item[] | null)[] = [];
		const { getByText, getByRole } = render(
			<Harness
				initial={[{ label: "Home" }]}
				options={{ fields: [labelField], collapsible: true, summary: "label" }}
				onEmit={(v) => emits.push(v)}
			/>,
		);
		await user.click(getByText("Home"));
		const input = getByRole("textbox") as HTMLInputElement;
		await user.clear(input);
		await user.type(input, "Start");
		expect(emits.at(-1)).toEqual([{ label: "Start" }]);
	});
});

describe("nested repeater (depth 2)", () => {
	test("edits a child sub-value and emits the nested tree at the right path", async () => {
		const user = userEvent.setup();
		const emits: (Item[] | null)[] = [];
		const { getAllByRole } = render(
			<Harness
				initial={[
					{
						label: "About",
						children: [{ label: "Team" }],
					},
				]}
				options={{ fields: [labelField, repeaterSubField("children", [labelField])] }}
				onEmit={(v) => emits.push(v)}
			/>,
		);
		// Expanded (non-collapsible) parent renders both the parent's label input
		// and the child repeater's label input. The child input is the second textbox.
		const inputs = getAllByRole("textbox") as HTMLInputElement[];
		expect(inputs.length).toBe(2);
		await user.clear(inputs[1] as HTMLElement);
		await user.type(inputs[1] as HTMLElement, "Crew");
		expect(emits.at(-1)).toEqual([{ label: "About", children: [{ label: "Crew" }] }]);
	});
});

describe("collapsible repeater: option labels in the summary", () => {
	const categoryOptions = [
		{ value: "01JF8Q", label: "News" },
		{ value: "01JF9R", label: "Sport" },
	];
	const category = (options: Record<string, unknown> = {}): SubField => ({
		kind: "select",
		name: "category",
		options: { options: categoryOptions, ...options },
		meta: {},
	});

	test("a select summary shows the picked option's label, not its id", () => {
		const { getByText, queryByText } = render(
			<Harness
				initial={[{ category: "01JF8Q" }]}
				options={{ fields: [category()], collapsible: true, summary: "category" }}
			/>,
		);
		expect(getByText("News")).toBeTruthy();
		expect(queryByText("01JF8Q")).toBeNull();
	});

	test("a multiple select joins its labels with a comma", () => {
		const { getByText } = render(
			<Harness
				initial={[{ category: ["01JF8Q", "01JF9R"] }]}
				options={{
					fields: [category({ multiple: true })],
					collapsible: true,
					summary: "category",
				}}
			/>,
		);
		expect(getByText("News, Sport")).toBeTruthy();
	});

	test("a value with no option keeps its raw id", () => {
		const { getByText } = render(
			<Harness
				initial={[{ category: "gone" }]}
				options={{ fields: [category()], collapsible: true, summary: "category" }}
			/>,
		);
		expect(getByText("gone")).toBeTruthy();
	});

	test("radio and checkbox list summaries read as labels too", () => {
		const radio: SubField = {
			kind: "radio",
			name: "status",
			options: { options: [{ value: "1", label: "Draft" }] },
			meta: {},
		};
		const tags: SubField = {
			kind: "checkboxlist",
			name: "tags",
			options: { options: categoryOptions },
			meta: {},
		};
		const first = render(
			<Harness
				initial={[{ status: 1 }]}
				options={{ fields: [radio], collapsible: true, summary: "status" }}
			/>,
		);
		expect(first.getByText("Draft")).toBeTruthy();
		first.unmount();
		const second = render(
			<Harness
				initial={[{ tags: ["01JF9R", "01JF8Q"] }]}
				options={{ fields: [tags], collapsible: true, summary: "tags" }}
			/>,
		);
		expect(second.getByText("Sport, News")).toBeTruthy();
	});

	test("the title follows a new pick without saving", async () => {
		const user = userEvent.setup();
		const { getByText, container } = render(
			<Harness
				initial={[{ category: "01JF8Q" }]}
				options={{
					fields: [category({ searchable: true })],
					collapsible: true,
					summary: "category",
				}}
			/>,
		);
		await user.click(getByText("News"));
		await pickOption(container, user, "select-search-category", "Sport");
		await waitFor(() => expect(container.textContent).toContain("Sport"));
		expect(container.querySelector("[aria-expanded]")?.textContent).toContain("Sport");
	});
});

describe("collapsible repeater: async option labels", () => {
	const rows = [
		{ value: "a", label: "Alpha" },
		{ value: "b", label: "Beta" },
		{ value: "c", label: "Gamma" },
	];
	const Wrap = wrap(() => new Response("{}"));

	function asyncCategory(onLoadMany: ReturnType<typeof mock>): SubField {
		return {
			kind: "select",
			name: "category",
			options: {
				searchable: true,
				query: async () => rows,
				onLoad: async (_ctx: unknown, value: string) => rows.find((r) => r.value === value),
				onLoadMany,
				optionValue: (row: unknown) => (row as { value: string }).value,
				optionLabel: (row: unknown) => (row as { label: string }).label,
			},
			meta: {},
		};
	}

	function lookupMock() {
		return mock(async (_ctx: unknown, values: string[]) =>
			rows.filter((r) => values.includes(r.value)),
		);
	}

	test("labels every saved row with one lookup by keys", async () => {
		const onLoadMany = lookupMock();
		const { findByText } = render(
			<Wrap>
				<Harness
					initial={[{ category: "a" }, { category: "b" }, { category: "a" }]}
					options={{
						fields: [asyncCategory(onLoadMany)],
						collapsible: true,
						summary: "category",
					}}
				/>
			</Wrap>,
		);
		expect(await findByText("Beta")).toBeTruthy();
		expect(onLoadMany).toHaveBeenCalledTimes(1);
		expect(onLoadMany.mock.calls[0]?.[1]).toEqual(["a", "b"]);
	});

	test("a failed lookup is asked again by itself", async () => {
		let fail = true;
		const onLoadMany = mock(async (_ctx: unknown, values: string[]) => {
			if (fail) {
				fail = false;
				throw new Error("network");
			}
			return rows.filter((r) => values.includes(r.value));
		});
		const { findByText, getByText } = render(
			<Wrap>
				<Harness
					initial={[{ category: "b" }]}
					options={{
						fields: [asyncCategory(onLoadMany)],
						collapsible: true,
						summary: "category",
					}}
				/>
			</Wrap>,
		);
		await waitFor(() => expect(onLoadMany).toHaveBeenCalledTimes(1));
		expect(getByText("b")).toBeTruthy();
		// No interaction: the retry is scheduled by the failure itself.
		expect(await findByText("Beta", undefined, { timeout: 2500 })).toBeTruthy();
		expect(onLoadMany).toHaveBeenCalledTimes(2);
	});

	test("a relation value whose lookup failed is asked again by itself", async () => {
		let fail = true;
		const onLoad = mock(async (_ctx: unknown, value: string) => {
			if (fail) {
				fail = false;
				throw new Error("network");
			}
			return rows.find((r) => r.value === value);
		});
		const author: SubField = {
			kind: "relation",
			name: "author",
			options: {
				query: async () => rows,
				onLoad,
				optionValue: (row: unknown) => (row as { value: string }).value,
				optionLabel: (row: unknown) => (row as { label: string }).label,
			},
			meta: {},
		};
		const { findByText } = render(
			<Wrap>
				<Harness
					initial={[{ author: "c" }]}
					options={{ fields: [author], collapsible: true, summary: "author" }}
				/>
			</Wrap>,
		);
		expect(await findByText("Gamma", undefined, { timeout: 2500 })).toBeTruthy();
		expect(onLoad).toHaveBeenCalledTimes(2);
	});

	test("a new row takes the label of the option picked in it, with no lookup", async () => {
		const user = userEvent.setup();
		const onLoadMany = lookupMock();
		const { getByText, container } = render(
			<Wrap>
				<Harness
					initial={[]}
					options={{
						fields: [asyncCategory(onLoadMany)],
						collapsible: true,
						summary: "category",
					}}
				/>
			</Wrap>,
		);
		await user.click(getByText("Add item"));
		await user.click(getByText("Untitled"));
		await pickOption(container, user, "select-search-category", "Gamma");
		await waitFor(() =>
			expect(container.querySelector("[aria-expanded]")?.textContent).toContain("Gamma"),
		);
		expect(onLoadMany).not.toHaveBeenCalled();
	});
});

async function pickOption(
	container: HTMLElement,
	user: ReturnType<typeof userEvent.setup>,
	testId: string,
	label: string,
): Promise<void> {
	const input = container.querySelector(`[data-testid="${testId}"]`);
	if (!(input instanceof HTMLElement)) {
		throw new Error(`${testId} not rendered`);
	}
	await user.click(input);
	const option = await waitFor(() => {
		const found = [...document.body.querySelectorAll("[role='option']")].find((el) =>
			el.textContent?.includes(label),
		);
		if (!(found instanceof HTMLElement)) {
			throw new Error(`option ${label} not listed`);
		}
		return found;
	});
	await user.click(option);
}
