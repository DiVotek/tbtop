/**
 * Layout dispatch tests: verifies that the persistent layout wrapper mounts
 * the correct shell based on the `layout` page prop.
 *
 * Mocks ONLY usePage + router from @inertiajs/react; the real Link passes
 * through. Bun mock.module is process-global, so a stub Link that dropped
 * props (data-testid, asChild) would leak into every later test file and
 * break actions that rely on asChild forwarding (M-95).
 */
import { describe, expect, mock, test } from "bun:test";
import * as inertiaReact from "@inertiajs/react";
import { render } from "@testing-library/react";

// ---------------------------------------------------------------------------
// Minimal @inertiajs/react mock — usePage + router only. Link stays REAL so
// no prop-dropping stub leaks across the process (mock.module is global).
// ---------------------------------------------------------------------------

type PageProps = Record<string, unknown>;
let currentProps: PageProps = {};

mock.module("@inertiajs/react", () => ({
	...inertiaReact,
	usePage: () => ({ props: currentProps, url: "/admin/test", flash: {} }),
	router: { post: mock(() => {}), on: mock(() => () => {}) },
}));

// Import after mock.module so the mock is in effect.
import { useTranslation } from "../i18n/i18n";
import { AdminPage } from "../inertia/AdminPage";
import { AdminLayoutShell } from "./AdminLayout";
import { CenterLayout } from "./CenterLayout";

function TranslationProbe() {
	const t = useTranslation();
	return <span data-testid="translated">{t("action.save")}</span>;
}

// ---------------------------------------------------------------------------
// CenterLayout unit tests
// ---------------------------------------------------------------------------

describe("CenterLayout", () => {
	test("CenterLayout: renders children without a sidebar or nav landmark", () => {
		const { getByText, queryByTestId } = render(
			<CenterLayout>
				<p>Centered content</p>
			</CenterLayout>,
		);
		expect(getByText("Centered content")).toBeTruthy();
		expect(queryByTestId("admin-sidebar")).toBeNull();
		expect(document.querySelector("aside")).toBeNull();
		expect(document.querySelector("nav")).toBeNull();
	});

	test("CenterLayout: full-viewport flex container centers content", () => {
		const { container } = render(
			<CenterLayout>
				<div>Inner</div>
			</CenterLayout>,
		);
		const wrapper = container.firstElementChild as HTMLElement;
		expect(wrapper.className).toContain("min-h-screen");
		const content = wrapper.firstElementChild as HTMLElement;
		expect(content.className).toContain("flex-1");
		expect(content.className).toContain("items-center");
		expect(content.className).toContain("justify-center");
	});
});

// ---------------------------------------------------------------------------
// AdminLayoutShell (existing shell) smoke test — confirms sidebar is present.
// ---------------------------------------------------------------------------

describe("AdminLayoutShell layout presence", () => {
	test("AdminLayoutShell: renders sidebar landmark", () => {
		const { getByTestId } = render(
			<AdminLayoutShell nav={[]} user={null} currentUrl="/">
				<div>Page</div>
			</AdminLayoutShell>,
		);
		expect(getByTestId("admin-sidebar")).toBeTruthy();
	});
});

// ---------------------------------------------------------------------------
// A center-layout page must resolve translations through the same provider
// tree as a shell page. Regresses if a `center` early return ever renders
// CenterLayout outside I18nProvider again.
// ---------------------------------------------------------------------------

describe("AdminPage.layout: provider parity between center and shell", () => {
	test("a center-layout page resolves translations from the panel's messages", () => {
		currentProps = {
			layout: "center",
			tbtop: { locale: "en", locales: ["en"], messages: { "action.save": "Enregistrer" } },
		};
		const { getByTestId } = render(AdminPage.layout(<TranslationProbe />));
		expect(getByTestId("translated").textContent).toBe("Enregistrer");
	});

	test("a shell-layout page still resolves translations from the panel's messages", () => {
		currentProps = {
			layout: "admin",
			tbtop: { locale: "en", locales: ["en"], messages: { "action.save": "Enregistrer" } },
		};
		const { getByTestId } = render(AdminPage.layout(<TranslationProbe />));
		expect(getByTestId("translated").textContent).toBe("Enregistrer");
	});
});

describe("AdminPage.layout: style preset on center pages", () => {
	test("a center-layout page puts the panel's style class on <html>", () => {
		document.documentElement.classList.remove("style-preset-vega", "style-preset-lyra");
		currentProps = { layout: "center", tbtop: { appearance: { stylePreset: "lyra" } } };
		render(AdminPage.layout(<div />));
		expect(document.documentElement.classList.contains("style-preset-lyra")).toBe(true);
	});

	test("a center-layout page without appearance falls back to the default style", () => {
		document.documentElement.classList.remove("style-preset-vega", "style-preset-lyra");
		currentProps = { layout: "center", tbtop: {} };
		render(AdminPage.layout(<div />));
		expect(document.documentElement.classList.contains("style-preset-vega")).toBe(true);
	});
});

describe("AdminPage.layout: signed-in user", () => {
	test("the profile dropdown shows the panel's tbtop.user", () => {
		currentProps = {
			layout: "admin",
			tbtop: { user: { id: 7, name: "Olena", email: "olena@example.com" } },
			auth: { user: { id: 1, name: "Host user", email: "host@example.com" } },
		};
		const { getByTestId } = render(AdminPage.layout(<div />));
		expect(getByTestId("profile-name").textContent).toBe("Olena");
	});

	test("a host-shared auth.user alone renders no profile dropdown", () => {
		currentProps = {
			layout: "admin",
			tbtop: {},
			auth: { user: { id: 1, name: "Host user", email: "host@example.com" } },
		};
		const { queryByTestId } = render(AdminPage.layout(<div />));
		expect(queryByTestId("profile-trigger")).toBeNull();
	});
});

// ---------------------------------------------------------------------------
// Sign-in screens share the panel's look: default theme and footer reach
// center pages as they reach shell pages.
// ---------------------------------------------------------------------------

describe("AdminPage.layout: panel look on center pages", () => {
	const footer = {
		kind: "row",
		options: {
			children: [{ kind: "displayText", options: { content: "Footer note" }, meta: {} }],
		},
		meta: {},
	};

	function clearThemeCookie() {
		document.cookie = "tbtop_theme=; path=/; max-age=0";
		document.documentElement.classList.remove("dark");
	}

	test("a center-layout page applies the panel's default theme", () => {
		clearThemeCookie();
		currentProps = { layout: "center", tbtop: { appearance: { defaultTheme: "dark" } } };
		render(AdminPage.layout(<div />));
		expect(document.documentElement.classList.contains("dark")).toBe(true);
	});

	test("a saved theme still wins over the default on a center page", () => {
		clearThemeCookie();
		document.cookie = "tbtop_theme=light; path=/";
		currentProps = { layout: "center", tbtop: { appearance: { defaultTheme: "dark" } } };
		render(AdminPage.layout(<div />));
		expect(document.documentElement.classList.contains("dark")).toBe(false);
		clearThemeCookie();
	});

	test("a panel with dark mode off keeps a center page light", () => {
		clearThemeCookie();
		document.cookie = "tbtop_theme=dark; path=/";
		currentProps = { layout: "center", tbtop: { appearance: { darkMode: false } } };
		render(AdminPage.layout(<div />));
		expect(document.documentElement.classList.contains("dark")).toBe(false);
		clearThemeCookie();
	});

	test("a center-layout page renders the panel's chrome footer", () => {
		currentProps = { layout: "center", tbtop: { chrome: { footer } } };
		const { getByText, container } = render(AdminPage.layout(<p>Sign in</p>));
		expect(getByText("Footer note")).toBeTruthy();
		expect(container.querySelector("footer")?.textContent).toContain("Footer note");
	});

	test("a center-layout page without a footer renders no footer element", () => {
		currentProps = { layout: "center", tbtop: { chrome: { footer: null } } };
		const { container } = render(AdminPage.layout(<p>Sign in</p>));
		expect(container.querySelector("footer")).toBeNull();
	});
});
