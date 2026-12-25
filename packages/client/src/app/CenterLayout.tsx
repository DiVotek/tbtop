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
}

/**
 * Chrome-less layout: full-viewport container with content centered
 * both horizontally and vertically. No sidebar, header, footer, or nav.
 */
export function CenterLayout({ children }: CenterLayoutProps) {
	return (
		<div className="flex min-h-screen items-center justify-center bg-background text-foreground">
			{children}
		</div>
	);
}

interface CenterLayoutShellProps {
	children: ReactNode;
	appearance?: Appearance | null;
	user?: ChromeUser | null;
	brand?: string | null;
	brandLogo?: BrandLogo | null;
	homeUrl?: string | null;
}

/**
 * The sign-in screens' shell: the panel's look (default theme, dark-mode
 * policy, style preset, density), as on every other page. No chrome areas.
 */
export function CenterLayoutShell({
	children,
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
				<CenterLayout>{children}</CenterLayout>
			</ChromeDataContext.Provider>
		</DensityContext.Provider>
	);
}
