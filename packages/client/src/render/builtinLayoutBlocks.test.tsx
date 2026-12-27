import { afterEach, beforeEach, expect, test } from "bun:test";
import { fireEvent, render } from "@testing-library/react";
import { type StructureNode, s } from "../structure/structure";
import { wrapForStructure } from "../structure/testFixtures";
import { clearBlockRegistry } from "./blockRegistry";
import { ensureBuiltinsRegistered } from "./registerBuiltins";
import { renderNode } from "./structureRenderer";

beforeEach(() => {
	clearBlockRegistry();
	ensureBuiltinsRegistered();
});

afterEach(() => {
	clearBlockRegistry();
	ensureBuiltinsRegistered();
});

// ---------------------------------------------------------------------------
// Row / Stack — restored default classes, no flex options
// ---------------------------------------------------------------------------

test("RowBlock renders default flex-row gap-2", () => {
	const node = s.row([]);
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toBe("flex flex-row [&>*]:min-w-0 gap-2");
});

test("StackBlock renders default flex-col gap-4", () => {
	const node = s.stack([]);
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toBe("flex flex-col [&>*]:min-w-0 gap-4");
});

// A row/flex child (e.g. tabs()) defaults to min-width:auto, which lets it
// push the row past its track when it can't otherwise shrink (documented
// shape: row([tabs(...), aside(...)])). Children need min-w-0 to shrink.
test("RowBlock gives its children min-w-0 so a wide child can shrink instead of overflowing", () => {
	const node = s.row([textNode("wide"), textNode("aside")]);
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("[&>*]:min-w-0");
});

test("FlexBlock gives its children min-w-0 so a wide child can shrink instead of overflowing", () => {
	const node = { kind: "flex", options: { direction: "row", children: [] }, meta: {} } as never;
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("[&>*]:min-w-0");
});

// ---------------------------------------------------------------------------
// FlexBlock — direction
// ---------------------------------------------------------------------------

test("FlexBlock direction:row renders flex flex-row", () => {
	const node = { kind: "flex", options: { direction: "row", children: [] }, meta: {} } as never;
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("flex-row");
	expect(el.className).toContain("flex");
});

test("FlexBlock direction:col renders flex flex-col", () => {
	const node = { kind: "flex", options: { direction: "col", children: [] }, meta: {} } as never;
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("flex-col");
});

// ---------------------------------------------------------------------------
// FlexBlock — default gap depends on direction
// ---------------------------------------------------------------------------

test("FlexBlock direction:row defaults to gap-2", () => {
	const node = { kind: "flex", options: { direction: "row", children: [] }, meta: {} } as never;
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("gap-2");
});

test("FlexBlock direction:col defaults to gap-4", () => {
	const node = { kind: "flex", options: { direction: "col", children: [] }, meta: {} } as never;
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("gap-4");
});

// ---------------------------------------------------------------------------
// FlexBlock — flex options
// ---------------------------------------------------------------------------

test("FlexBlock justify:between renders justify-between", () => {
	const node = {
		kind: "flex",
		options: { direction: "row", justify: "between", children: [] },
		meta: {},
	} as never;
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("justify-between");
});

test("FlexBlock align:center renders items-center", () => {
	const node = {
		kind: "flex",
		options: { direction: "row", align: "center", children: [] },
		meta: {},
	} as never;
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("items-center");
});

test("FlexBlock gap:6 renders gap-6", () => {
	const node = {
		kind: "flex",
		options: { direction: "row", gap: 6, children: [] },
		meta: {},
	} as never;
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("gap-6");
	expect(el.className).not.toContain("gap-2");
});

test("FlexBlock wrap:true renders flex-wrap", () => {
	const node = {
		kind: "flex",
		options: { direction: "row", wrap: true, children: [] },
		meta: {},
	} as never;
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("flex-wrap");
});

test("FlexBlock with all options renders all mapped classes", () => {
	const node = {
		kind: "flex",
		options: {
			direction: "row",
			justify: "between",
			align: "center",
			gap: 4,
			wrap: true,
			children: [],
		},
		meta: {},
	} as never;
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("flex");
	expect(el.className).toContain("flex-row");
	expect(el.className).toContain("justify-between");
	expect(el.className).toContain("items-center");
	expect(el.className).toContain("gap-4");
	expect(el.className).toContain("flex-wrap");
});

// ---------------------------------------------------------------------------
// TabsBlock — interactive switching + icon/badge
// ---------------------------------------------------------------------------

test("TabsBlock switches the visible panel when a trigger is clicked", () => {
	const body = (content: string): StructureNode => ({
		kind: "displayText",
		options: { content },
		meta: {},
	});
	const node = s.tabs([
		s.tab("General", body("First panel"), { icon: "star", badge: "2" }),
		s.tab("Advanced", body("Second panel")),
	]);
	const { getByTestId, getByText, queryByText } = render(renderNode(node));

	expect(getByText("First panel")).toBeTruthy();
	expect(queryByText("Second panel")).toBeNull();
	expect(getByTestId("tab-badge-General").textContent).toBe("2");

	fireEvent.mouseDown(getByTestId("tab-Advanced"));

	expect(getByText("Second panel")).toBeTruthy();
	expect(queryByText("First panel")).toBeNull();
});

test("TabsBlock selects a remaining tab when the active tab is removed", () => {
	const general = s.tab("General", textNode("First panel"), { name: "general" });
	const advanced = s.tab("Advanced", textNode("Second panel"), { name: "advanced" });
	const { getByTestId, queryByText, rerender } = render(
		renderNode(s.tabs([general, advanced], { name: "settings" })),
	);

	fireEvent.mouseDown(getByTestId("tab-Advanced"));
	expect(queryByText("Second panel")).toBeTruthy();

	rerender(renderNode(s.tabs([general], { name: "settings" })));

	expect(getByTestId("tab-panel-General").getAttribute("data-state")).toBe("active");
	expect(queryByText("First panel")).toBeTruthy();
});

test("TabsBlock opens the last tab flagged active instead of the first", () => {
	const node = s.tabs([
		s.tab("General", textNode("First panel")),
		s.tab("Advanced", textNode("Second panel"), { active: true }),
		s.tab("Danger", textNode("Third panel"), { active: true }),
	]);
	const { getByText, queryByText } = render(renderNode(node));

	expect(getByText("Third panel")).toBeTruthy();
	expect(queryByText("First panel")).toBeNull();
	expect(queryByText("Second panel")).toBeNull();
});

// ---------------------------------------------------------------------------
// GridBlock — breakpoint cols
// ---------------------------------------------------------------------------

function textNode(content: string): StructureNode {
	return { kind: "displayText", options: { content }, meta: {} };
}

test("GridBlock with an int cols renders the back-compat responsive classes", () => {
	const node = s.grid({ cols: 3 }, [textNode("a")]);
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toBe("grid [&>*]:min-w-0 gap-4 grid-cols-1 md:grid-cols-3");
});

test("GridBlock with a breakpoint object cols renders each prefixed class", () => {
	const node = s.grid({ cols: { sm: 1, md: 2, lg: 4 } }, [textNode("a")]);
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toBe(
		"grid [&>*]:min-w-0 gap-4 grid-cols-1 sm:grid-cols-1 md:grid-cols-2 lg:grid-cols-4",
	);
});

test("GridBlock with no cols defaults to a single column", () => {
	const node = s.grid({}, [textNode("a")]);
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toBe("grid [&>*]:min-w-0 gap-4 grid-cols-1");
});

// ---------------------------------------------------------------------------
// SectionBlock — description / icon / aside / collapsible / columns
// ---------------------------------------------------------------------------

test("SectionBlock renders title and description", () => {
	const node = s.section({ title: "Billing", description: "Payment details" }, [textNode("x")]);
	const { getByText } = render(renderNode(node));
	expect(getByText("Billing")).toBeTruthy();
	expect(getByText("Payment details")).toBeTruthy();
});

test("SectionBlock renders an icon", () => {
	const node = s.section({ title: "Billing", icon: "star" }, [textNode("x")]);
	const { container } = render(renderNode(node));
	expect(container.querySelector("svg")).not.toBeNull();
});

test("SectionBlock renders the aside child in its own slot", () => {
	const node = s.section({ title: "Profile", aside: textNode("Note") }, [textNode("Body")]);
	const { getByTestId, getByText } = render(renderNode(node));
	expect(getByTestId("section-aside").textContent).toBe("Note");
	expect(getByText("Body")).toBeTruthy();
});

test("SectionBlock columns renders children in a grid with the resolved classes", () => {
	const node = s.section({ title: "Grid section", columns: 2 }, [textNode("a"), textNode("b")]);
	const { getByTestId } = render(renderNode(node));
	const section = getByTestId("section-block");
	const body = section.querySelector("section > div:last-child") as HTMLElement;
	expect(body.className).toContain("grid-cols-1 md:grid-cols-2");
});

test("SectionBlock collapsible:true starts expanded by default and hides on toggle", () => {
	const node = s.section({ title: "Advanced", collapsible: true }, [textNode("Hidden?")]);
	const { getByTestId, getByText, queryByText } = render(renderNode(node));
	expect(getByText("Hidden?")).toBeTruthy();
	fireEvent.click(getByTestId("section-toggle"));
	expect(queryByText("Hidden?")).toBeNull();
});

test("SectionBlock toggle button reflects expanded state via aria-expanded", () => {
	const node = s.section({ title: "Advanced", collapsible: true }, [textNode("Hidden?")]);
	const { getByTestId } = render(renderNode(node));
	const toggle = getByTestId("section-toggle");
	expect(toggle.getAttribute("aria-expanded")).toBe("true");
	fireEvent.click(toggle);
	expect(toggle.getAttribute("aria-expanded")).toBe("false");
});

test("SectionBlock collapsible with collapsed:true starts collapsed", () => {
	const node = s.section({ title: "Advanced", collapsible: true, collapsed: true }, [
		textNode("Hidden initially"),
	]);
	const { queryByText, getByTestId, getByText } = render(renderNode(node));
	expect(queryByText("Hidden initially")).toBeNull();
	fireEvent.click(getByTestId("section-toggle"));
	expect(getByText("Hidden initially")).toBeTruthy();
});

test("SectionBlock aside stays visible when a collapsible section is collapsed", () => {
	const node = s.section({ title: "Advanced", aside: textNode("Status"), collapsible: true }, [
		textNode("Body"),
	]);
	const { getByTestId, queryByText } = render(renderNode(node));
	fireEvent.click(getByTestId("section-toggle"));
	expect(queryByText("Body")).toBeNull();
	expect(getByTestId("section-aside").textContent).toBe("Status");
});

// ---------------------------------------------------------------------------
// SectionBlock — header
// ---------------------------------------------------------------------------

test("SectionBlock without an action option renders no action link", () => {
	const node = s.section({ title: "Plain" }, [textNode("x")]);
	const { queryByTestId } = render(renderNode(node));
	expect(queryByTestId("section-action")).toBeNull();
});

// ---------------------------------------------------------------------------
// Field colSpan/colStart — generic column-placement wrapping
// ---------------------------------------------------------------------------

test("a grid child with a bare-int colSpan gets the field-col-place class and --col-span-md var", () => {
	const node = s.grid({ cols: 4 }, [
		{ kind: "displayText", options: { content: "wide", colSpan: 2 }, meta: {} },
	]);
	const { getByText } = render(renderNode(node));
	const wrapper = getByText("wide").closest(".field-col-place") as HTMLElement;
	expect(wrapper).not.toBeNull();
	expect(wrapper.style.getPropertyValue("--col-span-md")).toBe("2");
});

test("a bare-int colSpan does not set the unscoped --col-span var, so mobile stays span 1", () => {
	const node = s.grid({ cols: 4 }, [
		{ kind: "displayText", options: { content: "wide", colSpan: 2 }, meta: {} },
	]);
	const { getByText } = render(renderNode(node));
	const wrapper = getByText("wide").closest(".field-col-place") as HTMLElement;
	expect(wrapper.style.getPropertyValue("--col-span")).toBe("");
});

test("a grid child with a breakpoint colStart gets per-breakpoint --col-start-* vars", () => {
	const node = s.grid({ cols: 4 }, [
		{ kind: "displayText", options: { content: "shifted", colStart: { md: 2 } }, meta: {} },
	]);
	const { getByText } = render(renderNode(node));
	const wrapper = getByText("shifted").closest(".field-col-place") as HTMLElement;
	expect(wrapper.style.getPropertyValue("--col-start-md")).toBe("2");
});

test("a child without colSpan/colStart is not wrapped in field-col-place", () => {
	const node = s.grid({ cols: 2 }, [textNode("plain")]);
	const { getByText } = render(renderNode(node));
	expect(getByText("plain").closest(".field-col-place")).toBeNull();
});

// ---------------------------------------------------------------------------
// RowBlock variant:grid — cell chrome lives on the cell, trigger renders flat
// ---------------------------------------------------------------------------

test("RowBlock variant:grid gives each cell the bordered/hoverable chrome", () => {
	const node = s.row([s.action({ name: "restart", label: "Restart", url: "/restart" })], {
		variant: "grid",
	});
	const Wrap = wrapForStructure(() => new Response("{}"));
	const { getByTestId } = render(<Wrap>{renderNode(node)}</Wrap>);
	const cell = getByTestId("row-grid-item");
	expect(cell.className).toContain("border");
	expect(cell.className).toContain("hover:border-primary/50");
});

test("RowBlock variant:grid renders the action trigger without Button chrome (no border/shadow class)", () => {
	const node = s.row([s.action({ name: "restart", label: "Restart", url: "/restart" })], {
		variant: "grid",
	});
	const Wrap = wrapForStructure(() => new Response("{}"));
	const { getByTestId } = render(<Wrap>{renderNode(node)}</Wrap>);
	const trigger = getByTestId("action-restart");
	expect(trigger.dataset["variant"]).toBe("plain");
	// No visible border/background/shadow chrome; only the shared focus-ring
	// utilities (border-ring, ring-*) survive, which are invisible at rest.
	expect(trigger.className).not.toContain("bg-background");
	expect(trigger.className).not.toContain("shadow-xs");
	const visibleBorderClasses = trigger.className
		.split(" ")
		.filter((cls) => cls === "border" || cls.startsWith("border "));
	expect(visibleBorderClasses).toHaveLength(0);
});

test("RowBlock variant:grid trigger still renders the action's label as plain text", () => {
	const node = s.row([s.action({ name: "restart", label: "Restart", url: "/restart" })], {
		variant: "grid",
	});
	const Wrap = wrapForStructure(() => new Response("{}"));
	const { getByText } = render(<Wrap>{renderNode(node)}</Wrap>);
	expect(getByText("Restart")).toBeTruthy();
});

test("a normal (non-grid) RowBlock action keeps the regular Button chrome", () => {
	const node = s.row([s.action({ name: "restart", label: "Restart", url: "/restart" })]);
	const Wrap = wrapForStructure(() => new Response("{}"));
	const { getByTestId } = render(<Wrap>{renderNode(node)}</Wrap>);
	const trigger = getByTestId("action-restart");
	expect(trigger.dataset["variant"]).not.toBe("plain");
});

// ---------------------------------------------------------------------------
// options.class — generic escape hatch merged onto each block's root element
// ---------------------------------------------------------------------------

test("StackBlock merges options.class onto the root alongside the default classes", () => {
	const node = { kind: "stack", options: { children: [], class: "gap-6" }, meta: {} } as never;
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("flex-col");
	expect(el.className).toContain("gap-6");
	expect(el.className).not.toContain("gap-4");
});

test("FlexBlock merges options.class onto the root alongside the computed classes", () => {
	const node = {
		kind: "flex",
		options: { direction: "row", children: [], class: "custom-flex" },
		meta: {},
	} as never;
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("flex-row");
	expect(el.className).toContain("custom-flex");
});

test("GridBlock merges options.class onto the root alongside the grid classes", () => {
	const node = s.grid({ cols: 2, class: "custom-grid" }, [textNode("a")]);
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("grid-cols-1");
	expect(el.className).toContain("custom-grid");
});

// ---------------------------------------------------------------------------
// GridBlock — gap option (0-12, default 4, reuses the flex GAP scale)
// ---------------------------------------------------------------------------

test("GridBlock with gap:6 renders gap-6 instead of the gap-4 default", () => {
	const node = s.grid({ cols: 2, gap: 6 }, [textNode("a")]);
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("gap-6");
	expect(el.className).not.toContain("gap-4");
});

test("GridBlock with no gap option defaults to gap-4 (unchanged behavior)", () => {
	const node = s.grid({ cols: 2 }, [textNode("a")]);
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("gap-4");
});

// ---------------------------------------------------------------------------
// FlexBlock — variant:card (compact bordered toolbar strip)
// ---------------------------------------------------------------------------

test("FlexBlock variant:card adds the bordered card toolbar classes", () => {
	const node = {
		kind: "flex",
		options: { direction: "row", children: [], variant: "card" },
		meta: {},
	} as never;
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("rounded-surface");
	expect(el.className).toContain("border");
	expect(el.className).toContain("bg-card");
	expect(el.className).toContain("px-3");
	expect(el.className).toContain("py-2");
});

test("FlexBlock without variant does not add the card toolbar classes", () => {
	const node = { kind: "flex", options: { direction: "row", children: [] }, meta: {} } as never;
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).not.toContain("bg-card");
});

test("FlexBlock variant:card + options.class: class is present alongside the card classes", () => {
	const node = {
		kind: "flex",
		options: { direction: "row", children: [], variant: "card", class: "extra-class" },
		meta: {},
	} as never;
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("bg-card");
	expect(el.className).toContain("extra-class");
});

// ---------------------------------------------------------------------------
// StackBlock / RowBlock — gap and class must reach the DOM, not just FlexBlock/GridBlock
// ---------------------------------------------------------------------------

test("StackBlock with gap:6 renders gap-6 instead of the gap-4 default", () => {
	const node = s.stack([textNode("a")], { gap: 6 });
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("gap-6");
	expect(el.className).not.toContain("gap-4");
});

test("StackBlock without gap keeps the gap-4 default", () => {
	const node = s.stack([textNode("a")]);
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("gap-4");
});

test("RowBlock (non-grid) with gap:6 renders gap-6 instead of the gap-2 default", () => {
	const node = s.row([textNode("a")], { gap: 6 });
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("gap-6");
	expect(el.className).not.toContain("gap-2");
});

test("RowBlock (non-grid) without gap keeps the gap-2 default", () => {
	const node = s.row([textNode("a")]);
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("gap-2");
});

test("RowBlock (non-grid) merges options.class onto the root", () => {
	const node = { kind: "row", options: { children: [], class: "custom-row" }, meta: {} } as never;
	const { container } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("flex-row");
	expect(el.className).toContain("custom-row");
});

test("RowBlock variant:grid with gap:6 renders gap-6 instead of the gap-2 default", () => {
	const node = s.row([textNode("a")], { variant: "grid", gap: 6 });
	const { getByTestId } = render(renderNode(node));
	const grid = getByTestId("row-grid");
	expect(grid.className).toContain("gap-6");
	expect(grid.className).not.toContain("gap-2");
});

test("RowBlock variant:grid without gap keeps the gap-2 default", () => {
	const node = s.row([textNode("a")], { variant: "grid" });
	const { getByTestId } = render(renderNode(node));
	const grid = getByTestId("row-grid");
	expect(grid.className).toContain("gap-2");
});

test("RowBlock variant:grid merges options.class onto the root alongside the grid classes", () => {
	const node = {
		kind: "row",
		options: { children: [], variant: "grid", class: "custom-row-grid" },
		meta: {},
	} as never;
	const { getByTestId } = render(renderNode(node));
	const grid = getByTestId("row-grid");
	expect(grid.className).toContain("grid-cols-2");
	expect(grid.className).toContain("custom-row-grid");
});

// row([tabs, aside]) is the documented detail shape: on a phone it stacks
// (a w-80 aside beside the main column overlapped it), and on wide screens
// the main column takes the free width instead of hugging its content.
test("RowBlock with an aside stacks below md and lets the main column grow", () => {
	const aside = { kind: "aside", options: { children: [] }, meta: {} } as never;
	const node = s.row([textNode("main"), aside]);
	const { container, getByTestId } = render(renderNode(node));
	const el = container.firstElementChild as HTMLElement;
	expect(el.className).toContain("flex-col");
	expect(el.className).toContain("md:flex-row");
	expect(el.className).toContain("md:[&>*:not([data-testid=aside-block])]:flex-1");
	expect(getByTestId("aside-block").className).toContain("md:w-80");
	expect(getByTestId("aside-block").className).toContain("w-full");
});

// actionsRow() is a row of buttons: on a narrow screen they wrap instead of
// running off the edge. Rows of other content keep their single line.
test("RowBlock wraps when every child is an action", () => {
	const action = (name: string) =>
		({ kind: "action", name, options: { label: name }, meta: {} }) as never;
	const Wrap = wrapForStructure(() => new Response("{}"));
	const { container } = render(<Wrap>{renderNode(s.row([action("a"), action("b")]))}</Wrap>);
	expect(container.querySelector(".flex-row")?.className).toContain("flex-wrap");
	const mixed = render(<Wrap>{renderNode(s.row([textNode("x"), action("c")]))}</Wrap>);
	expect(mixed.container.querySelector(".flex-row")?.className).not.toContain("flex-wrap");
});

test("FlexBlock card row centres its items unless align is set", () => {
	const flex = (options: Record<string, unknown>) =>
		(
			render(
				renderNode({
					kind: "flex",
					options: { direction: "row", children: [], ...options },
					meta: {},
				} as never),
			).container.firstElementChild as HTMLElement
		).className;
	expect(flex({ variant: "card" })).toContain("items-center");
	expect(flex({ variant: "card", align: "start" })).toContain("items-start");
	expect(flex({ variant: "card", align: "start" })).not.toContain("items-center");
	expect(flex({})).not.toContain("items-center");
});
