import type { ReactNode } from "react";
import type { Appearance } from "./appearance";
import {
	type BrandLogo,
	type ChromeData,
	ChromeDataContext,
	type ChromeUser,
} from "./chromeContext";
import { DensityContext } from "./densityContext";
import { StylePresetSync, ThemeSync } from "./ThemeSync";

interface CenterLayoutProps {
	children: ReactNode;
	/** The panel's footer, under the centered content; omitted when null. */
	footer?: ReactNode;
}

/**
 * Chrome-less layout: full-viewport container with content centered
 * both horizontally and vertically. No sidebar, header or nav; the
 * panel's footer, when it has one, sits at the bottom.
 */
export function CenterLayout({ children, footer }: CenterLayoutProps) {
	return (
		<div className="flex min-h-screen flex-col bg-background text-foreground">
			<div className="flex flex-1 items-center justify-center">{children}</div>
			{footer ? <footer>{footer}</footer> : null}
		</div>
	);
}

interface CenterLayoutShellProps {
	children: ReactNode;
	footer?: ReactNode;
	appearance?: Appearance | null;
	user?: ChromeUser | null;
	brand?: string | null;
	brandLogo?: BrandLogo | null;
	homeUrl?: string | null;
}

/**
 * The sign-in screens' shell: the panel's look (default theme, dark-mode
 * policy, style preset, density) and footer, as on every other page.
 */
export function CenterLayoutShell({
	children,
	footer,
	appearance,
	user,
	brand,
	brandLogo,
	homeUrl,
}: CenterLayoutShellProps) {
	const chromeData: ChromeData = {
		nav: [],
		user: user ?? null,
		currentUrl: "",
		brand: brand ?? null,
		brandLogo,
		orientation: "vertical",
		homeUrl,
		darkMode: appearance?.darkMode,
		defaultTheme: appearance?.defaultTheme,
	};

	return (
		<DensityContext.Provider value={appearance?.density ?? "default"}>
			<ChromeDataContext.Provider value={chromeData}>
				<ThemeSync />
				{/* AdminLayout syncs the style itself; auth pages need it too
				    when the host's root view predates the server-side class. */}
				<StylePresetSync preset={appearance?.stylePreset} />
				<CenterLayout footer={footer}>{children}</CenterLayout>
			</ChromeDataContext.Provider>
		</DensityContext.Provider>
	);
}
