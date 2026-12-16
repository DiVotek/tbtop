/**
 * Table column visibility toggle + localStorage persistence.
 * Scenario 6 from slice D.
 */
import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { renderNode } from "../render/structureRenderer";
import { s } from "./structure";
import { wrapForStructure as wrap } from "./testFixtures";

beforeEach(() => {
	localStorage.clear();
});

afterEach(() => {
	localStorage.clear();
});

function getTableHeaders(container: HTMLElement): string[] {
	return Array.from(container.querySelectorAll("table thead th")).map(
		(th) => th.textContent ?? "",
	);
}

/**
 * Open the column-visibility Radix DropdownMenu.
 * Radix listens to pointerdown on the trigger (not just click).
 */
function openColumnVisibility(trigger: HTMLElement): void {
	fireEvent.pointerDown(trigger, { bubbles: true, cancelable: true, isPrimary: true });
	fireEvent.click(trigger);
}

describe("Table: column visibility", () => {
	test("TableColumnVisibility: toggle hides column from the grid", async () => {
		const node = s.table({
			query: async () => [{ id: "1", title: "Hello", views: 42 }],
			columns: [
				{ name: "title", label: "Title" },
				{ name: "views", label: "Views" },
			],
		});
		const Wrap = wrap(() => new Response("{}"));
		const { findByTestId, getByTestId, container } = render(<Wrap>{renderNode(node)}</Wrap>);
		await findByTestId("table-block");
		expect(getTableHeaders(container)).toContain("Title");
		expect(getTableHeaders(container)).toContain("Views");

		// Open dropdown and toggle off "Views"
		act(() => {
			openColumnVisibility(getByTestId("column-visibility-trigger"));
		});
		act(() => {
			fireEvent.click(getByTestId("column-toggle-views"));
		});

		await waitFor(() => {
			expect(getTableHeaders(container)).not.toContain("Views");
		});
		expect(getTableHeaders(container)).toContain("Title");
	});

	test("TableColumnVisibility: hidden column restores when toggled on again", async () => {
		const node = s.table({
			query: async () => [{ id: "1", title: "Hello", views: 42 }],
			columns: [
				{ name: "title", label: "Title" },
				{ name: "views", label: "Views" },
			],
		});
		const Wrap = wrap(() => new Response("{}"));
		const { findByTestId, getByTestId, container } = render(<Wrap>{renderNode(node)}</Wrap>);
		await findByTestId("table-block");

		// Toggle views off
		act(() => {
			openColumnVisibility(getByTestId("column-visibility-trigger"));
		});
		act(() => {
			fireEvent.click(getByTestId("column-toggle-views"));
		});
		await waitFor(() => expect(getTableHeaders(container)).not.toContain("Views"));

		// Re-open dropdown and toggle views on again
		act(() => {
			openColumnVisibility(getByTestId("column-visibility-trigger"));
		});
		act(() => {
			fireEvent.click(getByTestId("column-toggle-views"));
		});
		await waitFor(() => expect(getTableHeaders(container)).toContain("Views"));
	});

	test("TableColumnVisibility: persists toggled state to localStorage", async () => {
		const node = s.table({
			query: async () => [{ id: "1", title: "Hello", views: 42 }],
			columns: [
				{ name: "title", label: "Title" },
				{ name: "views", label: "Views" },
			],
		});
		const Wrap = wrap(() => new Response("{}"));
		const { findByTestId, getByTestId, container } = render(<Wrap>{renderNode(node)}</Wrap>);
		await findByTestId("table-block");

		act(() => {
			openColumnVisibility(getByTestId("column-visibility-trigger"));
		});
		act(() => {
			fireEvent.click(getByTestId("column-toggle-views"));
		});
		await waitFor(() => expect(getTableHeaders(container)).not.toContain("Views"));

		const key = "tbtop:table.title-views.columns.v2";
		const stored = localStorage.getItem(key);
		expect(stored).not.toBeNull();
		const parsed = JSON.parse(stored ?? "{}") as Record<string, boolean>;
		expect(parsed.views).toBe(false);
		expect(parsed.title).toBeUndefined();
	});

	test("TableColumnVisibility: restores columns from localStorage on remount", async () => {
		const tableId = "title-views";
		localStorage.setItem(`tbtop:table.${tableId}.columns.v2`, JSON.stringify({ views: false }));

		const node = s.table({
			query: async () => [{ id: "1", title: "Hello", views: 42 }],
			columns: [
				{ name: "title", label: "Title" },
				{ name: "views", label: "Views" },
			],
		});
		const Wrap = wrap(() => new Response("{}"));
		const { findByTestId, container } = render(<Wrap>{renderNode(node)}</Wrap>);
		await findByTestId("table-block");

		await waitFor(() => {
			expect(getTableHeaders(container)).not.toContain("Views");
		});
		expect(getTableHeaders(container)).toContain("Title");
	});

	describe("visibleFrom", () => {
		const realWidth = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "offsetWidth");
		let gridWidth = 390;

		beforeEach(() => {
			// No layout in the test DOM: give the grid box a width, nothing else.
			Object.defineProperty(HTMLElement.prototype, "offsetWidth", {
				configurable: true,
				get(this: HTMLElement) {
					return this.dataset.testid === "table-grid-box"
						? gridWidth
						: (realWidth?.get?.call(this) ?? 0);
				},
			});
		});

		afterEach(() => {
			if (realWidth) {
				Object.defineProperty(HTMLElement.prototype, "offsetWidth", realWidth);
			}
		});

		const node = () =>
			s.table({
				query: async () => [{ id: "1", title: "Hello", views: 42 }],
				columns: [
					{ name: "title", label: "Title" },
					{ name: "views", label: "Views", visibleFrom: "md" },
				],
			});

		test("a narrow table hides the column; the menu shows it off and turns it on", async () => {
			gridWidth = 390;
			const Wrap = wrap(() => new Response("{}"));
			const { findByTestId, getByTestId, container } = render(
				<Wrap>{renderNode(node())}</Wrap>,
			);
			await findByTestId("table-block");
			await waitFor(() => expect(getTableHeaders(container)).toContain("Title"));
			expect(getTableHeaders(container)).not.toContain("Views");
			expect(container.querySelectorAll("tbody td").length).toBeGreaterThan(0);
			for (const td of container.querySelectorAll("tbody td")) {
				expect(td.textContent).not.toBe("42");
			}

			act(() => {
				openColumnVisibility(getByTestId("column-visibility-trigger"));
			});
			expect(getByTestId("column-toggle-views").getAttribute("aria-checked")).toBe("false");
			act(() => {
				fireEvent.click(getByTestId("column-toggle-views"));
			});
			await waitFor(() => expect(getTableHeaders(container)).toContain("Views"));
		});

		test("a wide table shows every column", async () => {
			gridWidth = 800;
			const Wrap = wrap(() => new Response("{}"));
			const { findByTestId, container } = render(<Wrap>{renderNode(node())}</Wrap>);
			await findByTestId("table-block");
			await waitFor(() => expect(getTableHeaders(container)).toContain("Views"));
		});
	});
});
