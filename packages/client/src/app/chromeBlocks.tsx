import { Link } from "@inertiajs/react";
import { ChevronDownIcon } from "lucide-react";
import { type Translate, useLocale, useTranslation } from "../i18n/i18n";
import type { RenderProps } from "../render/blockRegistry";
import { useAutosaveStatus } from "../structure/useFormAutosave";
import { useFormDirty } from "../structure/useFormDirty";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuTrigger,
} from "../ui/dropdown-menu";
import { type BrandLogo, type ChromeData, useChromeData } from "./chromeContext";
import { NavGroupDropdown } from "./navGroupDropdown";
import { NavGroupSection } from "./navGroupSection";
import { ProfileDropdown } from "./ProfileDropdown";
import { RailDrawerNav, RailStrip } from "./railNav";

// The predefined chrome block kinds (navMenu / userMenu / logo /
// localeSwitcher / spacer). Option-less on the wire — all data flows
// from ChromeDataContext, so the server-authored chrome trees and the
// legacy shell defaults render through the same components.

export function NavMenuBlock() {
	const { nav, currentUrl, orientation } = useChromeData();
	// Topbar: each group is an inline dropdown. The mobile drawer reuses this
	// block under a "vertical" override, so it still renders the stacked tree.
	if (orientation === "horizontal") {
		return (
			<nav className="flex flex-row items-center gap-1" data-testid="admin-sidebar">
				{nav.map((group) => (
					<NavGroupDropdown key={group.key} group={group} currentUrl={currentUrl} />
				))}
			</nav>
		);
	}
	if (orientation === "rail-sidebar") {
		return <RailStrip />;
	}
	if (orientation === "rail-drawer") {
		return <RailDrawerNav />;
	}
	// Rail (collapsed sidebar): a vertical strip of group icons, each opening
	// its items in a dropdown to the right.
	if (orientation === "rail") {
		return (
			<nav className="flex flex-col items-center gap-1" data-testid="admin-sidebar">
				{nav.map((group) => (
					<NavGroupDropdown key={group.key} group={group} currentUrl={currentUrl} rail />
				))}
			</nav>
		);
	}
	return (
		<nav className="flex flex-col gap-4" data-testid="admin-sidebar">
			{nav.map((group) => (
				<NavGroupSection key={group.key} group={group} currentUrl={currentUrl} />
			))}
		</nav>
	);
}

interface UserMenuOptions {
	/** false hides the built-in language section of the dropdown. */
	locales?: boolean;
}

// Options are partial (not RenderProps): the default header renders the
// block directly, outside the registry.
export function UserMenuBlock({ options }: { options?: UserMenuOptions }) {
	const { user } = useChromeData();
	return <ProfileDropdown user={user} showLocales={options?.locales !== false} />;
}

export function LogoBlock() {
	const t = useTranslation();
	const { brand, brandLogo, logoSlot, homeUrl, orientation } = useChromeData();
	const title = brand ?? t("nav.title");
	// The rail-sidebar column is narrow: a brand name would overflow it, and a
	// logo is fitted into the same square the first letter otherwise fills.
	const content = logoSlot ?? (
		<LogoContent title={title} logo={brandLogo} orientation={orientation} />
	);
	if (homeUrl) {
		return (
			<Link href={homeUrl} className="text-lg font-semibold">
				{content}
			</Link>
		);
	}
	// No home URL on the wire (older server / shell used standalone) — plain text.
	return <div className="text-lg font-semibold">{content}</div>;
}

function LogoContent({
	title,
	logo,
	orientation,
}: {
	title: string;
	logo: BrandLogo | null | undefined;
	orientation: ChromeData["orientation"];
}) {
	if (logo) {
		// The collapsed topbar-sidebar rail is as narrow as the rail-sidebar column.
		const fitSquare = orientation === "rail-sidebar" || orientation === "rail";
		return <BrandLogoImage logo={logo} alt={title} fitSquare={fitSquare} />;
	}
	if (orientation === "rail-sidebar") {
		return (
			<span className="flex size-9 items-center justify-center rounded-surface bg-primary text-primary-foreground">
				{title.charAt(0)}
			</span>
		);
	}
	return <>{title}</>;
}

/** The panel logo; a dark variant swaps in under the `.dark` root class, so a theme flip needs no re-render. */
function BrandLogoImage({
	logo,
	alt,
	fitSquare,
}: {
	logo: BrandLogo;
	alt: string;
	fitSquare: boolean;
}) {
	const className = fitSquare ? "size-9 object-contain" : "w-auto max-w-full object-contain";
	const style = fitSquare ? undefined : { height: logo.height ?? "1.5rem" };
	if (!logo.darkSrc) {
		return <img src={logo.src} alt={alt} className={className} style={style} />;
	}
	return (
		<>
			<img src={logo.src} alt={alt} className={`${className} dark:hidden`} style={style} />
			<img
				src={logo.darkSrc}
				alt={alt}
				className={`${className} hidden dark:block`}
				style={style}
			/>
		</>
	);
}

interface LocaleSwitcherOptions {
	/** "buttons" (default): a code per button. "dropdown": one trigger + menu. */
	variant?: "buttons" | "dropdown";
}

export function LocaleSwitcherBlock({ options }: RenderProps<LocaleSwitcherOptions>) {
	const { locale, setLocale, available } = useLocale();
	if (available.length === 0) {
		return null;
	}
	if (options?.variant === "dropdown") {
		return <LocaleDropdown locale={locale} setLocale={setLocale} available={available} />;
	}
	return <LocaleButtons locale={locale} setLocale={setLocale} available={available} />;
}

interface LocaleVariantProps {
	locale: string;
	setLocale: (code: string) => void;
	available: string[];
}

function LocaleButtons({ locale, setLocale, available }: LocaleVariantProps) {
	return (
		<div className="flex items-center gap-1" data-testid="locale-switcher">
			{available.map((code) => (
				<button
					key={code}
					type="button"
					className="flex size-8 items-center justify-center rounded-surface text-xs uppercase hover:bg-accent data-[active=true]:font-medium"
					data-active={locale === code}
					data-testid={`locale-switcher-${code}`}
					onClick={() => setLocale(code)}
				>
					{code}
				</button>
			))}
		</div>
	);
}

function LocaleDropdown({ locale, setLocale, available }: LocaleVariantProps) {
	return (
		<DropdownMenu>
			<DropdownMenuTrigger
				data-testid="locale-switcher"
				className="inline-flex h-8 items-center gap-1 rounded-surface px-3 text-xs uppercase hover:bg-accent focus:outline-none focus-visible:ring-2 focus-visible:ring-ring"
			>
				{locale}
				<ChevronDownIcon className="size-3.5 shrink-0 opacity-60" aria-hidden />
			</DropdownMenuTrigger>
			<DropdownMenuContent align="end" className="min-w-0" data-testid="locale-switcher-menu">
				{available.map((code) => (
					<DropdownMenuItem
						key={code}
						className="cursor-pointer justify-center text-xs uppercase data-[active=true]:font-medium"
						data-active={locale === code}
						data-testid={`locale-switcher-${code}`}
						onSelect={() => setLocale(code)}
					>
						{code}
					</DropdownMenuItem>
				))}
			</DropdownMenuContent>
		</DropdownMenu>
	);
}

export function SpacerBlock() {
	return <div className="flex-1" data-testid="chrome-spacer" />;
}

interface UnsavedIndicatorOptions {
	label?: string;
}

/**
 * "Unsaved changes" hint for the nearest enclosing form. Renders nothing
 * outside a form, and nothing while that form is clean — dirty state comes
 * from the same FormController.isDirty useUnsavedGuard's caller reads,
 * via the shared useFormDirty hook.
 */
export function UnsavedIndicatorBlock({ options }: RenderProps<UnsavedIndicatorOptions>) {
	const t = useTranslation();
	const isDirty = useFormDirty();
	if (process.env.NODE_ENV !== "production" && isDirty === null) {
		console.warn('[tbtop] "unsavedIndicator" rendered outside a form — nothing to track.');
	}
	const autosave = useAutosaveStatus();
	if (!isDirty) {
		return autosave?.state === "saved" && autosave.savedAt ? (
			<AutosavedHint savedAt={autosave.savedAt} t={t} />
		) : null;
	}
	const saving = autosave?.state === "saving";
	return (
		<span
			className="inline-flex items-center gap-1.5 text-xs text-muted-foreground"
			aria-live="polite"
			data-testid="unsaved-indicator"
		>
			<span className="h-1.5 w-1.5 rounded-full bg-amber-500" aria-hidden />
			{saving ? t("form.autosave.saving") : (options?.label ?? t("form.unsaved"))}
		</span>
	);
}

/** A clean form whose last save was an autosave: "Saved at 12:41" instead of nothing. */
function AutosavedHint({ savedAt, t }: { savedAt: Date; t: Translate }) {
	const time = savedAt.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
	return (
		<span
			className="inline-flex items-center gap-1.5 text-xs text-muted-foreground"
			aria-live="polite"
			data-testid="autosaved-indicator"
		>
			<span className="h-1.5 w-1.5 rounded-full bg-emerald-500" aria-hidden />
			{t("form.autosave.saved_at").replace("{time}", time)}
		</span>
	);
}
