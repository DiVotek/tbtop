/**
 * Special-purpose table cell renderers for badge, boolean, and icon kinds.
 * These are thin display-only components — no bindings, no form state.
 */
import { type ReactNode, useState } from "react";
import { cn } from "../../lib/cn";
import { newTabAttrs } from "../../lib/externalUrl";
import { Badge } from "../../ui/badge";
import { colorShapeClass } from "../colorShape";
import { imageShapeClass } from "../imageShape";
import type { TableColumn, TableColumnIconMapEntry } from "../types";
import { resolveColorClasses } from "./colorRegistry";
import { resolveIcon } from "./iconRegistry";

// ─── Badge cell ───────────────────────────────────────────────────────────────

interface BadgeCellProps {
	value: unknown;
	col: TableColumn;
}

export function BadgeCell({ value, col }: BadgeCellProps): ReactNode {
	const str = value != null ? String(value) : "";
	const colorName = col.badge?.colors?.[str];
	const classes = resolveColorClasses(colorName);
	const text = col.badge?.labels?.[str] ?? str;
	return (
		<Badge className={cn(classes.bg, classes.text, "border-transparent")}>{text || "—"}</Badge>
	);
}

// ─── Boolean cell ─────────────────────────────────────────────────────────────

interface BooleanCellProps {
	value: unknown;
	col: TableColumn;
}

export function BooleanIconCell({ value, col }: BooleanCellProps): ReactNode {
	if (value == null) {
		return <span className="text-muted-foreground">—</span>;
	}
	const truthy = Boolean(value);
	const iconName = truthy ? (col.boolean?.trueIcon ?? "check") : (col.boolean?.falseIcon ?? "x");
	const colorName = truthy
		? (col.boolean?.trueColor ?? "success")
		: (col.boolean?.falseColor ?? "muted");
	const Icon = resolveIcon(iconName);
	const classes = resolveColorClasses(colorName);
	if (!Icon) {
		return <span className={classes.icon}>{truthy ? "✓" : "✗"}</span>;
	}
	return <Icon className={cn("size-4", classes.icon)} aria-hidden />;
}

// ─── Icon-map cell ────────────────────────────────────────────────────────────

interface IconCellProps {
	value: unknown;
	col: TableColumn;
}

export function IconMapCell({ value, col }: IconCellProps): ReactNode {
	const str = value != null ? String(value) : "";
	const entry = col.iconMap?.[str];
	if (!entry) {
		// Unknown value — render as text fallback
		return <span>{str || "—"}</span>;
	}
	const { icon, color } = normalizeIconMapEntry(entry);
	const Icon = resolveIcon(icon);
	const classes = resolveColorClasses(color);
	if (!Icon) {
		return <span className={classes.icon}>{str}</span>;
	}
	return <Icon className={cn("size-4", classes.icon)} role="img" aria-label={str} />;
}

/**
 * An iconMap entry is either an icon name string (shorthand for
 * { icon: name }) or the full { icon, color? } object — Column::iconMap()
 * and DisplayValueBlock::icon() (PHP) both document this either shape.
 */
function normalizeIconMapEntry(entry: TableColumnIconMapEntry): {
	icon: string;
	color?: string;
} {
	if (typeof entry === "string") {
		return { icon: entry };
	}
	return entry;
}

// ─── Image cell ───────────────────────────────────────────────────────────────

interface ImageCellProps {
	value: unknown;
	col: TableColumn;
	/** Resolved row/static tooltip — used as the alt-text fallback when col.alt is absent. */
	tooltip?: string;
}

function normalizeImageUrl(value: unknown): string {
	return typeof value === "string" ? value : "";
}

export function ImageCell({ value, col, tooltip }: ImageCellProps): ReactNode {
	const url = normalizeImageUrl(value);
	if (!url) {
		return <span data-testid="image-cell" />;
	}
	// Keyed by url so a refetch that brings a new url retries the load.
	return <LoadedImage key={url} url={url} col={col} tooltip={tooltip} />;
}

type LoadedImageProps = Omit<ImageCellProps, "value"> & { url: string };

function LoadedImage({ url, col, tooltip }: LoadedImageProps): ReactNode {
	const [hasFailed, setHasFailed] = useState(false);
	if (hasFailed) {
		return <span data-testid="image-cell" />;
	}
	return (
		<span data-testid="image-cell">
			<img
				src={url}
				alt={col.alt ?? tooltip ?? ""}
				className={cn("h-10 w-10 object-cover", imageShapeClass(col.shape))}
				onError={() => setHasFailed(true)}
			/>
		</span>
	);
}

// ─── Color cell ─────────────────────────────────────────────────────────────────

const HEX_COLOR_RE = /^#(?:[0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/;

interface ColorCellProps {
	value: unknown;
	col: TableColumn;
}

export function ColorCell({ value, col }: ColorCellProps): ReactNode {
	const hex = typeof value === "string" ? value.trim() : "";
	if (!HEX_COLOR_RE.test(hex)) {
		return <span className="text-muted-foreground">—</span>;
	}
	return (
		<span
			data-testid="color-cell"
			title={hex}
			className={cn("inline-block size-6 border border-border", colorShapeClass(col.shape))}
			style={{ backgroundColor: hex }}
		/>
	);
}

// ─── Time cell ──────────────────────────────────────────────────────────────

interface TimeCellProps {
	value: unknown;
}

/** Server pre-formats the time string via KindFormat; render it verbatim. */
export function TimeCell({ value }: TimeCellProps): ReactNode {
	if (value == null || value === "") {
		return <span className="text-muted-foreground">—</span>;
	}
	return <span>{String(value)}</span>;
}

// ─── Link cell ──────────────────────────────────────────────────────────────

interface LinkCellProps {
	value: unknown;
	col: TableColumn;
}

const SAFE_LINK_PROTOCOLS = new Set(["http:", "https:", "mailto:", "tel:"]);

function normalizeLinkUrl(value: unknown): string | undefined {
	if (typeof value !== "string" || value.trim() === "") {
		return undefined;
	}
	try {
		const parsed = new URL(value, "https://tabletop.invalid");
		return SAFE_LINK_PROTOCOLS.has(parsed.protocol) ? value : undefined;
	} catch {
		return undefined;
	}
}

/**
 * Renders the per-row URL resolved server-side (Column::link()). A null/empty
 * value renders nothing. stopPropagation keeps the click from also firing the
 * row's rowClick/recordUrl navigation. When an icon is configured, the cell
 * shows the icon only (no link text); otherwise it falls back to the URL.
 */
export function LinkCell({ value, col }: LinkCellProps): ReactNode {
	const url = normalizeLinkUrl(value);
	if (!url) {
		return null;
	}
	const external = col.link?.external === true;
	const Icon = col.link?.icon ? resolveIcon(col.link.icon) : undefined;
	return (
		<a
			href={url}
			onClick={(e) => e.stopPropagation()}
			className="inline-flex items-center gap-1 text-primary hover:underline"
			{...newTabAttrs(external)}
		>
			{Icon ? (
				<Icon
					className="h-3.5 w-3.5 text-muted-foreground hover:text-foreground"
					aria-hidden
				/>
			) : (
				url
			)}
		</a>
	);
}
