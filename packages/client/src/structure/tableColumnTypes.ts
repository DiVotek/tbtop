/**
 * TableColumn and its per-kind option shapes — split out of types.ts to keep
 * that file under the line-count cap. Re-exported from types.ts so existing
 * `import type { TableColumn } from "../types"` call sites are unaffected.
 */
import type { ReactNode } from "react";
import type { FieldConstraints } from "../inertia/constraints";
import type { CopyableConfig } from "./copyable";
import type { StructureNode } from "./structure";

export interface TableColumnIcon {
	name: string;
	position?: "left" | "right";
}

export interface TableColumnBadgeOptions {
	colors?: Record<string, string>;
	/** Display text per stored value; colors still key by the stored value. */
	labels?: Record<string, string>;
}

export interface TableColumnBooleanOptions {
	trueIcon?: string;
	falseIcon?: string;
	trueColor?: string;
	falseColor?: string;
}

export interface TableColumnIconMapEntryObject {
	icon: string;
	color?: string;
}

/**
 * A bare string is shorthand for { icon: <string> } — Column::iconMap() and
 * DisplayValueBlock::icon() (PHP) both document `array{icon, color?}|string`
 * per entry; IconMapCell normalizes either shape.
 */
export type TableColumnIconMapEntry = TableColumnIconMapEntryObject | string;

export interface TableColumnLinkOptions {
	external?: boolean;
	icon?: string;
}

/** One declared summary; `custom` is a Summary::using() value, shown as returned. */
export interface TableColumnSummary {
	type: "sum" | "avg" | "min" | "max" | "count" | "custom";
	label?: string;
}

export interface TableColumn<TRow = unknown> {
	name: string;
	label?: string;
	/** Field kind whose cell component renders the value (server-authored tables). */
	kind?: string;
	render?: (row: TRow) => ReactNode;

	// --- wire-contract additions ---
	sortable?: boolean;
	searchable?: boolean;
	/** Renders a per-column search input in the table header. */
	columnSearchable?: boolean;
	toggleable?: boolean;
	hiddenByDefault?: boolean;
	/**
	 * Hidden by default while the table is narrower than this container size
	 * (`sm` 24rem … `xl` 36rem); an explicit choice in the column menu wins.
	 */
	visibleFrom?: "sm" | "md" | "lg" | "xl";
	align?: "left" | "center" | "right";
	icon?: TableColumnIcon;
	width?: string;
	/** Pinned to the left edge on horizontal scroll; sticky columns lead the list. */
	sticky?: boolean;
	wrap?: boolean;
	/** Keeps the complete cell content on one line without truncating it. */
	noWrap?: boolean;
	/** Wraps the cell value onto at most this many lines, ellipsis on the last. */
	lineClamp?: number;
	/** Export dialog settings: the file's header, and `on: false` to leave it unticked. */
	export?: { label?: string; on?: false };
	/** Summaries shown under the column (footer and row groups); values come with the rows. */
	summaries?: TableColumnSummary[];
	tooltip?: string;
	/** Muted secondary line under the cell's primary content. */
	description?: string;
	/** Nested leaf columns when kind is "group". */
	columns?: TableColumn[];
	/** Emphasized primary link-style cell text (e.g. a title column driving rowClick). */
	emphasized?: boolean;
	/** Small muted cell text — secondary metadata columns (dates, parents, counts). */
	muted?: boolean;
	/** Explicit server-side date/datetime format — the cell renders the projected string as-is. */
	format?: string;
	/** Uppercase wide-tracked cell text — short code-like values (types, statuses). */
	uppercase?: boolean;
	copyable?: CopyableConfig;
	translatable?: boolean;
	badge?: TableColumnBadgeOptions;
	boolean?: TableColumnBooleanOptions;
	iconMap?: Record<string, TableColumnIconMapEntry>;
	shape?: "square" | "circular" | "rounded";
	alt?: string;
	link?: TableColumnLinkOptions;
	/** Display node rendered before the value — in display mode and inside the inline editor (boolean ignores it). */
	prefix?: StructureNode;
	/** Display node rendered after the value, e.g. a unit or currency code. */
	suffix?: StructureNode;
	editable?: {
		as: "boolean" | "text" | "select" | "number";
		constraints?: FieldConstraints;
		/** Static options for an inline select column ({value, label}). */
		options?: Array<{ value: string; label: string }>;
		/** Editor attributes; number columns carry their step here. */
		input?: { step?: number | "any" };
	};
}
