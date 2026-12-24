import type { ReactNode } from "react";
import { cn } from "../lib/cn";
import { OrientationProvider } from "./chromeContext";
import { useDensity } from "./densityContext";
import { SidebarDrawer } from "./SidebarDrawer";
import { ShellMain } from "./shellMain";

export interface ShellFrameProps {
	sidebar: ReactNode;
	header: ReactNode;
	footer: ReactNode;
	children: ReactNode;
	/** Tailwind max-w class centering page content; full-bleed when absent. */
	maxWidth?: string;
}

/**
 * Classes every frame's header bar carries. On a phone the bar must fit the
 * viewport: header actions that have an icon drop their label to the screen
 * reader (it stays their accessible name), and the profile trigger shows only
 * its initials (ProfileDropdown).
 */
export const HEADER_BAR_CLASS =
	"sticky top-0 z-30 flex min-w-0 items-center border-b bg-background max-sm:[&_[data-slot=action-label]]:sr-only";

/**
 * Default layout: persistent left sidebar, header strip, mobile drawer. The
 * sidebar is pinned to the viewport (sticky + full height) instead of
 * scrolling with the page; if its nav content overflows, the scrollbar
 * appears inside that content area, not on the whole aside.
 */
export function SidebarFrame({ sidebar, header, footer, children, maxWidth }: ShellFrameProps) {
	const density = useDensity();
	return (
		<div className="flex min-h-screen bg-background text-foreground">
			<aside
				className={cn(
					"sticky top-0 hidden h-screen shrink-0 flex-col gap-4 overflow-hidden border-r p-4 lg:flex",
					density === "compact" ? "w-48" : "w-56",
				)}
			>
				<div className="min-h-0 flex-1 overflow-y-auto">{sidebar}</div>
			</aside>
			<div className="flex min-w-0 flex-1 flex-col">
				<header className={cn(HEADER_BAR_CLASS, "justify-end gap-3 px-6 py-3 max-sm:px-4")}>
					<SidebarDrawer sidebar={sidebar} />
					{header}
				</header>
				<ShellMain maxWidth={maxWidth}>{children}</ShellMain>
				{footer && <footer>{footer}</footer>}
			</div>
		</div>
	);
}

/**
 * Topbar layout: one horizontal bar holds the nav inline on wide screens.
 * The bar wraps the sidebar tree in a "horizontal" orientation so its nav
 * groups render as dropdowns; `[&>*]:contents` dissolves the tree's own
 * wrapper so its logo + nav flow as bar items. On mobile the same tree
 * drops into the burger drawer under the page-level "vertical" orientation
 * — stacked, identical to the sidebar layout.
 */
export function TopbarFrame({ sidebar, header, footer, children, maxWidth }: ShellFrameProps) {
	return (
		<div className="flex min-h-screen flex-col bg-background text-foreground">
			<header className={cn(HEADER_BAR_CLASS, "gap-4 px-4 py-3 lg:px-6")}>
				<SidebarDrawer sidebar={sidebar} />
				<div className="hidden min-w-0 flex-1 items-center gap-6 lg:flex [&>*]:contents">
					<OrientationProvider orientation="horizontal">{sidebar}</OrientationProvider>
				</div>
				<div className="ml-auto flex shrink-0 items-center gap-3">{header}</div>
			</header>
			<ShellMain maxWidth={maxWidth}>{children}</ShellMain>
			{footer && <footer>{footer}</footer>}
		</div>
	);
}
