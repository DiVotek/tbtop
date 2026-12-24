import { describe, expect, test } from "bun:test";
import { render } from "@testing-library/react";
import { renderNode } from "../render/structureRenderer";
import { type StructureNode, s } from "../structure/structure";
import { wrapForStructure as wrap } from "../structure/testFixtures";
import { AdminLayoutShell, type NavigationLayout } from "./AdminLayout";
import { ProfileDropdown } from "./ProfileDropdown";

// The header bar must fit a phone: labels of icon actions and the profile
// name go to the screen reader below `sm`, and stay the controls' names.
const LAYOUTS: NavigationLayout[] = ["sidebar", "topbar", "topbar-sidebar", "rail-sidebar"];

describe("header fits a phone", () => {
	for (const navigation of LAYOUTS) {
		test(`${navigation}: the header hides icon-action labels below sm`, () => {
			const { container } = render(
				<AdminLayoutShell nav={[]} user={null} currentUrl="/admin" navigation={navigation}>
					<div />
				</AdminLayoutShell>,
			);
			const header = container.querySelector("header") as HTMLElement;
			expect(header.className).toContain("max-sm:[&_[data-slot=action-label]]:sr-only");
			expect(header.className).toContain("min-w-0");
		});
	}

	test("an action with an icon wraps its label so the header can hide it", async () => {
		// The wire carries `icon` from the server DSL; the client builder doesn't type it.
		const site: StructureNode = {
			kind: "action",
			name: "site",
			options: { label: "View site", url: "/", icon: { name: "globe", position: "left" } },
			meta: {},
		};
		const node = s.stack([site]);
		const Wrap = wrap(() => new Response("{}"));
		const { findByTestId } = render(<Wrap>{renderNode(node)}</Wrap>);
		const button = await findByTestId("action-site");
		const label = button.querySelector('[data-slot="action-label"]');
		expect(label?.textContent).toBe("View site");
		expect(button.textContent).toBe("View site");
	});

	test("an action without an icon keeps a bare label (nothing to hide it behind)", async () => {
		const node = s.stack([s.action({ name: "plain", label: "Plain", url: "/" })]);
		const Wrap = wrap(() => new Response("{}"));
		const { findByTestId } = render(<Wrap>{renderNode(node)}</Wrap>);
		const button = await findByTestId("action-plain");
		expect(button.querySelector('[data-slot="action-label"]')).toBeNull();
	});

	test("the profile name is screen-reader-only on a phone and truncates elsewhere", () => {
		const { getByTestId } = render(<ProfileDropdown user={{ name: "Alice Smith" }} />);
		const name = getByTestId("profile-name");
		expect(name.className).toContain("max-sm:sr-only");
		expect(name.className).toContain("truncate");
		expect(getByTestId("profile-trigger").textContent).toContain("Alice Smith");
	});
});
