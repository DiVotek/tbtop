/**
 * useColumnVisibility rules:
 * - a column absent from stored overrides follows the current default (hiddenByDefault)
 * - a stored explicit choice overrides the default
 * - a stored entry for a column that no longer exists is ignored
 * - two toggles fired before a rerender both take effect (no lost update)
 * - a stored non-object value (e.g. JSON `null`) falls back to defaults, no crash
 * - visibleFrom hides by default below its width, shows at or above it, and an
 *   unknown width hides nothing
 * - turning a narrow-hidden column on is an explicit choice that holds at any width
 */
import { beforeEach, describe, expect, test } from "bun:test";
import { act, render } from "@testing-library/react";
import type { TableColumn } from "../types";
import { useColumnVisibility } from "./useColumnVisibility";

interface HarnessProps {
	columns: TableColumn[];
	tableName: string;
	width?: number;
	onReady: (visible: Set<string>, toggleColumn: (name: string) => void) => void;
}

function Harness({ columns, tableName, width, onReady }: HarnessProps) {
	const { visibleColumns, toggleColumn } = useColumnVisibility(columns, tableName, width);
	onReady(visibleColumns, toggleColumn);
	return null;
}

function renderVisibility(columns: TableColumn[], tableName: string, width?: number): Set<string> {
	let visible = new Set<string>();
	render(
		<Harness
			columns={columns}
			tableName={tableName}
			width={width}
			onReady={(v) => (visible = v)}
		/>,
	);
	return visible;
}

const COLUMNS: TableColumn[] = [
	{ name: "title" },
	{ name: "author" },
	{ name: "notes", hiddenByDefault: true },
];

beforeEach(() => {
	localStorage.clear();
});

describe("useColumnVisibility", () => {
	test("a column absent from storage follows the current default", () => {
		localStorage.setItem("tbtop:table.books.columns.v2", JSON.stringify({}));

		const visible = renderVisibility(COLUMNS, "books");

		expect(visible.has("title")).toBe(true);
		expect(visible.has("author")).toBe(true);
		expect(visible.has("notes")).toBe(false);
	});

	test("an explicit user choice overrides the default", () => {
		localStorage.setItem(
			"tbtop:table.books.columns.v2",
			JSON.stringify({ author: false, notes: true }),
		);

		const visible = renderVisibility(COLUMNS, "books");

		expect(visible.has("author")).toBe(false);
		expect(visible.has("notes")).toBe(true);
		expect(visible.has("title")).toBe(true);
	});

	test("an entry for a column that no longer exists is ignored", () => {
		localStorage.setItem(
			"tbtop:table.books.columns.v2",
			JSON.stringify({ retiredColumn: true, title: false }),
		);

		const visible = renderVisibility(COLUMNS, "books");

		expect(visible.has("title")).toBe(false);
		expect([...visible].includes("retiredColumn")).toBe(false);
	});

	test("two toggles fired before a rerender both take effect", () => {
		let visible = new Set<string>();
		let toggle: (name: string) => void = () => {};
		render(
			<Harness
				columns={COLUMNS}
				tableName="books"
				onReady={(v, t) => {
					visible = v;
					toggle = t;
				}}
			/>,
		);

		act(() => {
			toggle("author");
			toggle("notes");
		});

		expect(visible.has("author")).toBe(false);
		expect(visible.has("notes")).toBe(true);

		const stored = JSON.parse(
			localStorage.getItem("tbtop:table.books.columns.v2") ?? "{}",
		) as Record<string, boolean>;
		expect(stored.author).toBe(false);
		expect(stored.notes).toBe(true);
	});

	test("a stored non-object value falls back to the current default", () => {
		localStorage.setItem("tbtop:table.books.columns.v2", "null");

		const visible = renderVisibility(COLUMNS, "books");

		expect(visible.has("title")).toBe(true);
		expect(visible.has("author")).toBe(true);
		expect(visible.has("notes")).toBe(false);
	});

	// 16px root font: md = 28rem = 448px.
	const RESPONSIVE: TableColumn[] = [
		{ name: "title" },
		{ name: "views", visibleFrom: "md" },
		{ name: "notes", visibleFrom: "md", hiddenByDefault: true },
	];

	test("visibleFrom hides by default below its width and shows from it", () => {
		const narrow = renderVisibility(RESPONSIVE, "posts", 390);
		expect(narrow.has("title")).toBe(true);
		expect(narrow.has("views")).toBe(false);

		const wide = renderVisibility(RESPONSIVE, "posts", 448);
		expect(wide.has("views")).toBe(true);
		// hiddenByDefault still holds at any width.
		expect(wide.has("notes")).toBe(false);
	});

	test("visibleFrom hides nothing while the width is unknown", () => {
		expect(renderVisibility(RESPONSIVE, "posts", undefined).has("views")).toBe(true);
		expect(renderVisibility(RESPONSIVE, "posts", 0).has("views")).toBe(true);
	});

	test("turning a narrow-hidden column on holds at every width", () => {
		let visible = new Set<string>();
		let toggle: (name: string) => void = () => {};
		const onReady = (v: Set<string>, t: (name: string) => void) => {
			visible = v;
			toggle = t;
		};
		const { rerender } = render(
			<Harness columns={RESPONSIVE} tableName="posts" width={390} onReady={onReady} />,
		);
		expect(visible.has("views")).toBe(false);

		act(() => toggle("views"));
		expect(visible.has("views")).toBe(true);
		expect(JSON.parse(localStorage.getItem("tbtop:table.posts.columns.v2") ?? "{}")).toEqual({
			views: true,
		});

		rerender(<Harness columns={RESPONSIVE} tableName="posts" width={1200} onReady={onReady} />);
		expect(visible.has("views")).toBe(true);
		rerender(<Harness columns={RESPONSIVE} tableName="posts" width={360} onReady={onReady} />);
		expect(visible.has("views")).toBe(true);
	});
});
