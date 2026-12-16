import { describe, expect, test } from "bun:test";
import { fireEvent, render } from "@testing-library/react";
import { AdminLayoutShell } from "./AdminLayout";
import type { NavGroup } from "./chromeContext";
import { DensityContext } from "./densityContext";
import { containsActive, NavItemLink } from "./navGroupSection";

const USER = { name: "Alice", email: "alice@example.com" };

const NAV: NavGroup[] = [
	{
		key: "Overview",
		group: "Overview",
		icon: { name: "star", position: "left" },
		items: [
			{
				label: "Dashboard",
				href: "/admin/dashboard",
				icon: { name: "star", position: "left" },
			},
		],
	},
	{
		key: "Content",
		group: "Content",
		collapsible: true,
		items: [
			{
				label: "Iconic",
				href: "/admin/iconic",
				icon: { name: "file-text", position: "left" },
				badge: "3",
				badgeColor: "danger",
			},
			{ label: "Plain", href: "/admin/plain" },
		],
	},
	{
		key: "System",
		group: "System",
		description: "Settings and tools",
		collapsible: true,
		collapsed: true,
		items: [{ label: "Settings", href: "/admin/settings" }],
	},
];

function renderNav() {
	return render(
		<AdminLayoutShell nav={NAV} user={USER} currentUrl="/admin">
			<div />
		</AdminLayoutShell>,
	);
}

describe("NavGroupSection", () => {
	test("renders an item icon (svg) and a color-mapped badge", () => {
		const { getByText, getByTestId } = renderNav();
		const link = getByText("Iconic").closest("a");
		expect(link?.querySelector("svg")).toBeTruthy();

		const badge = getByTestId("nav-badge");
		expect(badge.textContent).toBe("3");
		// badgeColor "danger" resolves through the shared color registry.
		expect(badge.className).toContain("bg-destructive");
	});

	test("an item without an icon renders no svg", () => {
		const { getByText } = renderNav();
		expect(getByText("Plain").closest("a")?.querySelector("svg")).toBeNull();
	});

	test("a non-collapsible group renders its heading icon", () => {
		const { getByText } = renderNav();
		// Overview is a plain group: the only svg in its heading is the group icon.
		expect(getByText("Overview").parentElement?.querySelector("svg")).toBeTruthy();
	});

	test("a group's description stays under its heading while the group is collapsed", () => {
		const { getByTestId, queryByText } = renderNav();

		expect(queryByText("Settings")).toBeNull();
		expect(getByTestId("nav-group-toggle-System").nextElementSibling?.textContent).toBe(
			"Settings and tools",
		);
	});

	test("a collapsible group toggles its items on click", () => {
		const { getByTestId, getByText, queryByText } = renderNav();
		expect(getByText("Iconic")).toBeTruthy();

		fireEvent.click(getByTestId("nav-group-toggle-Content"));
		expect(queryByText("Iconic")).toBeNull();

		fireEvent.click(getByTestId("nav-group-toggle-Content"));
		expect(getByText("Iconic")).toBeTruthy();
	});

	test("a collapsed group hides its items until expanded", () => {
		const { getByTestId, getByText, queryByText } = renderNav();
		expect(queryByText("Settings")).toBeNull();

		fireEvent.click(getByTestId("nav-group-toggle-System"));
		expect(getByText("Settings")).toBeTruthy();
	});

	test("persists a group's collapse choice to localStorage on toggle", () => {
		window.localStorage.clear();
		const { getByTestId } = renderNav();

		fireEvent.click(getByTestId("nav-group-toggle-Content")); // collapse Content
		const stored = JSON.parse(window.localStorage.getItem("tbtop:nav-collapsed") ?? "{}");
		expect(stored.Content).toBe(false);
	});

	test("restores a stored collapse choice over the server default", () => {
		window.localStorage.clear();
		// System defaults collapsed; a stored "expanded" should win on load.
		window.localStorage.setItem("tbtop:nav-collapsed", JSON.stringify({ System: true }));

		const { getByText } = renderNav();
		expect(getByText("Settings")).toBeTruthy();
	});

	test.each([
		"null",
		"[]",
		JSON.stringify({ System: "yes" }),
	])("ignores invalid stored collapse state %s and uses the server default", (stored) => {
		window.localStorage.setItem("tbtop:nav-collapsed", stored);

		const { queryByText } = renderNav();
		expect(queryByText("Settings")).toBeNull();
	});

	test("when key differs from the localized group label, the label renders but the testid and persistence key follow the stable key", () => {
		window.localStorage.clear();
		const localizedNav: NavGroup[] = [
			{
				key: "content",
				group: "Контент",
				collapsible: true,
				items: [{ label: "Iconic", href: "/admin/iconic" }],
			},
		];
		const { getByTestId, getByText, queryByText } = render(
			<AdminLayoutShell nav={localizedNav} user={USER} currentUrl="/admin">
				<div />
			</AdminLayoutShell>,
		);

		expect(getByText("Контент")).toBeTruthy();
		fireEvent.click(getByTestId("nav-group-toggle-content"));
		expect(queryByText("Iconic")).toBeNull();

		const stored = JSON.parse(window.localStorage.getItem("tbtop:nav-collapsed") ?? "{}");
		expect(stored.content).toBe(false);
	});

	test("an ungrouped bucket (group: null) renders its items with no heading and no group indent", () => {
		const nav: NavGroup[] = [
			{ key: "", group: null, items: [{ label: "Dashboard", href: "/admin/dashboard" }] },
			{ key: "Content", group: "Content", items: [{ label: "Posts", href: "/admin/posts" }] },
		];
		const { getByText, container } = render(
			<AdminLayoutShell nav={nav} user={USER} currentUrl="/admin">
				<div />
			</AdminLayoutShell>,
		);

		const dashboard = getByText("Dashboard").closest("a");
		const posts = getByText("Posts").closest("a");
		expect(dashboard).toBeTruthy();
		expect(posts?.parentElement?.className).toContain("pl-5");
		expect(dashboard?.parentElement?.className).not.toContain("pl-5");
		// Only one group heading exists in the sidebar: Content.
		const headings = Array.from(container.querySelectorAll('[data-sidebar="group-label"]'));
		expect(headings.map((el) => el.textContent)).toEqual(["Content"]);
	});

	test("an ungrouped parent with children keeps them expandable in the sidebar", () => {
		const nav: NavGroup[] = [
			{
				key: "",
				group: null,
				items: [
					{
						label: "Settings",
						href: "/admin/settings",
						children: [{ label: "General", href: "/admin/settings/general" }],
					},
				],
			},
		];
		const { getByTestId, getByText, queryByText } = render(
			<AdminLayoutShell nav={nav} user={USER} currentUrl="/admin">
				<div />
			</AdminLayoutShell>,
		);

		expect(queryByText("General")).toBeNull();
		fireEvent.click(getByTestId("nav-item-toggle-/admin/settings"));
		expect(getByText("General")).toBeTruthy();
	});
});

describe("NavItemLink density", () => {
	const ITEM = { label: "Posts", href: "/admin/posts" };

	test("default density uses px-2 py-1.5", () => {
		const { getByText } = render(<NavItemLink item={ITEM} currentUrl="/admin" />);
		const link = getByText("Posts").closest("a");
		expect(link?.className).toContain("px-2");
		expect(link?.className).toContain("py-1.5");
	});

	test("compact density uses px-3 py-2", () => {
		const { getByText } = render(
			<DensityContext.Provider value="compact">
				<NavItemLink item={ITEM} currentUrl="/admin" />
			</DensityContext.Provider>,
		);
		const link = getByText("Posts").closest("a");
		expect(link?.className).toContain("px-3");
		expect(link?.className).toContain("py-2");
	});
});

describe("navigation active URL matching", () => {
	const item = { label: "Post", href: "/admin/post" };

	test("does not highlight a link that only shares a pathname prefix", () => {
		const { getByText } = render(<NavItemLink item={item} currentUrl="/admin/posts" />);
		const link = getByText("Post").closest("a");
		expect(link?.className).not.toContain("bg-accent font-medium");
		expect(link?.hasAttribute("data-active")).toBe(false);
	});

	test("treats the root link as exact-only", () => {
		expect(containsActive({ label: "Home", href: "/" }, "/admin/posts")).toBe(false);
	});

	test("matches nested pathname segments and ignores query strings and hashes", () => {
		const posts = { label: "Posts", href: "/admin/posts?view=all" };
		expect(containsActive(posts, "/admin/posts/42?tab=edit#content")).toBe(true);
	});

	test("does not expand an ancestor for an unrelated prefix match", () => {
		const parent = {
			label: "Content",
			href: "/admin/content",
			children: [item],
		};
		expect(containsActive(parent, "/admin/posts")).toBe(false);
	});
});

describe("NavItemNode (nested nav)", () => {
	const NESTED_NAV: NavGroup[] = [
		{
			key: "System",
			group: "System",
			items: [
				{
					label: "Settings",
					href: "/admin/settings",
					children: [
						{ label: "General", href: "/admin/settings/general" },
						{ label: "Mail", href: "/admin/settings/mail" },
					],
				},
			],
		},
	];

	function renderNested(currentUrl = "/admin") {
		return render(
			<AdminLayoutShell nav={NESTED_NAV} user={USER} currentUrl={currentUrl}>
				<div />
			</AdminLayoutShell>,
		);
	}

	test("children are hidden until the parent toggle is expanded", () => {
		const { queryByText } = renderNested();
		expect(queryByText("General")).toBeNull();
		expect(queryByText("Mail")).toBeNull();
	});

	test("clicking the parent toggle reveals its children", () => {
		const { getByTestId, getByText } = renderNested();
		fireEvent.click(getByTestId("nav-item-toggle-/admin/settings"));
		expect(getByText("General")).toBeTruthy();
		expect(getByText("Mail")).toBeTruthy();
	});

	test("auto-expands when the current URL matches a descendant", () => {
		const { getByText } = renderNested("/admin/settings/general");
		expect(getByText("General")).toBeTruthy();
	});

	test("reopens when navigation changes to a descendant URL", () => {
		const { getByTestId, getByText, queryByText, rerender } = renderNested();
		const toggle = getByTestId("nav-item-toggle-/admin/settings");
		expect(queryByText("General")).toBeNull();

		rerender(
			<AdminLayoutShell nav={NESTED_NAV} user={USER} currentUrl="/admin/settings/general">
				<div />
			</AdminLayoutShell>,
		);

		expect(getByText("General")).toBeTruthy();
		expect(toggle.getAttribute("aria-expanded")).toBe("true");
	});

	test("the parent row itself still links to its own page", () => {
		const { getByText } = renderNested();
		expect(getByText("Settings").closest("a")?.getAttribute("href")).toBe("/admin/settings");
	});
});

describe("NavItemLink truncation tooltip", () => {
	const LONG = { label: "Price import: suppliers", href: "/admin/price-import" };

	// happy-dom has no layout: give the label span the widths a browser would.
	function stubWidths(label: HTMLElement, scrollWidth: number, clientWidth: number) {
		Object.defineProperty(label, "scrollWidth", { configurable: true, value: scrollWidth });
		Object.defineProperty(label, "clientWidth", { configurable: true, value: clientWidth });
	}

	function renderSidebarItem() {
		const view = render(<NavItemLink item={LONG} currentUrl="/admin" shape="sidebar-button" />);
		const label = view.getByText(LONG.label);
		const link = label.closest("a") as HTMLElement;
		return { ...view, label, link };
	}

	test("keyboard focus on a truncated sidebar item shows the full label", async () => {
		const { label, link, findByRole } = renderSidebarItem();
		stubWidths(label, 240, 120);
		fireEvent.focus(link);
		expect((await findByRole("tooltip")).textContent).toBe(LONG.label);
	});

	test("an item that fits shows no tooltip on focus", () => {
		const { label, link, queryByRole } = renderSidebarItem();
		stubWidths(label, 120, 120);
		fireEvent.focus(link);
		expect(queryByRole("tooltip")).toBeNull();
		expect(document.querySelector("[data-slot='tooltip-content']")).toBeNull();
	});

	test("measures when it opens, so a label cut off after a resize still gets it", async () => {
		const { label, link, findByRole, queryByRole } = renderSidebarItem();
		stubWidths(label, 120, 120);
		fireEvent.focus(link);
		expect(queryByRole("tooltip")).toBeNull();
		fireEvent.blur(link);
		stubWidths(label, 240, 120);
		fireEvent.focus(link);
		expect((await findByRole("tooltip")).textContent).toBe(LONG.label);
	});

	test("dropdown rows (menu shape) show no tooltip even when truncated", () => {
		const { getByText, queryByRole } = render(<NavItemLink item={LONG} currentUrl="/admin" />);
		const label = getByText(LONG.label);
		stubWidths(label, 240, 120);
		fireEvent.focus(label.closest("a") as HTMLElement);
		expect(queryByRole("tooltip")).toBeNull();
		expect(document.querySelector("[data-slot='tooltip-content']")).toBeNull();
	});
});
