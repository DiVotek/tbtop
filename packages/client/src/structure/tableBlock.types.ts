/**
 * Shared prop/option shapes + the query-context stub for TableBlock/TableBody.
 * Split out of tableBlock.tsx to keep that file under the size cap.
 */

import type { ReactNode } from "react";
import type { ModalSize } from "../ui/modal-shell";
import type { AsyncBlock } from "./asyncBlock";
import type { SummaryValues } from "./table/normalize";
import type {
	ActionConfig,
	ClientActionContext,
	ListQueryParams,
	StructureNode,
	TableColumn,
	TableController,
	TablePaginationOptions,
	TableTab,
} from "./types";

/** Row-grouping config: partitions contiguous rows sharing `column`'s value. */
export interface TableGroupsConfig {
	column: string;
	/** The group header is a toggle that hides or shows its rows. */
	collapsible?: boolean;
	/** Every group starts collapsed, showing only its header. */
	collapsed?: boolean;
}

export type SaveCellArgs = { column: string; id: string; value: unknown };

export interface TableEmptyState {
	heading?: string;
	description?: string;
	icon?: string;
}

export interface TableBlockOptions extends AsyncBlock {
	/** Server-assigned table name — used to namespace URL query state. */
	name?: string;
	query: (ctx: ClientActionContext) => Promise<unknown>;
	/**
	 * Shown in place of the rows while the first page loads. Since 0.8.3 it replaces only
	 * the grid: the toolbar, tabs and header actions stay mounted around it, so it should
	 * not render its own table chrome. Defaults to a row skeleton.
	 */
	loading?: ReactNode;
	columns: TableColumn[];
	rowActions?: ActionConfig[];
	bulkActions?: ActionConfig[];
	searchable?: string[];
	filters?: StructureNode[];
	filtersIn?: "modal" | "inline" | "aside";
	/** filtersIn === "aside": start with the panel hidden until the toolbar opens it. */
	filtersCollapsed?: boolean;
	tabs?: TableTab[];
	pagination?: TablePaginationOptions;
	rowClick?: string;
	searchPlaceholder?: string;
	emptyState?: TableEmptyState;
	headerActions?: ActionConfig[];
	recordUrl?: boolean;
	recordUrlNewTab?: boolean;
	/** Hides the toolbar (search/filters/column-visibility) and pagination footer. */
	embedded?: boolean;
	/** Hides just the search input in the toolbar. Tabs/headerActions are unaffected. */
	searchInput?: boolean;
	/** Hides just the column-visibility ("Columns") dropdown in the toolbar. */
	columnToggle?: boolean;
	/** Require an explicit Apply action before filter changes narrow the query. */
	deferFilters?: boolean;
	/** Grid column count for the filters form layout (1-4). */
	filtersFormColumns?: number;
	/** Width of the filters modal; only meaningful when filtersIn === "modal". */
	filtersFormWidth?: ModalSize;
	/** Partitions contiguous rows sharing a column's value under group headers. */
	groups?: TableGroupsConfig;
	/** Present when the table declares reorderable(); carries the sort column. */
	reorder?: { column: string };
	/** Server-declared poll interval in seconds (poll()); clamped to 5s on the client. */
	poll?: number;
	/** Materialized by materialize.ts — takes actionCtx + args; bound in TableBlock. */
	saveCell?: (ctx: ClientActionContext, args: SaveCellArgs) => Promise<unknown>;
	/** Materialized by materialize.ts — the export endpoint of one of this table's ExportActions. */
	exportUrl?: (action: string) => string;
	/** Materialized by materialize.ts — POSTs the new id order; bound in TableBlock. */
	/** offset: the page's first row position in the whole list (0 on page 1). */
	reorderRows?: (ctx: ClientActionContext, ids: string[], offset: number) => Promise<unknown>;
}

export interface TableBodyProps {
	rows: Record<string, unknown>[];
	total: number | undefined;
	hasMore: boolean | undefined;
	/** Footer summaries by column (Column::summarize()). */
	summaries?: SummaryValues;
	isReloading: boolean;
	/** First-load placeholder shown in place of the grid; the chrome around it stays. */
	loadingSlot?: ReactNode;
	columns: TableColumn[];
	rowActions?: ActionConfig[];
	bulkActions?: ActionConfig[];
	queryParams: ListQueryParams;
	onChangeParams: (patch: Partial<ListQueryParams>) => void;
	onRefresh: () => void;
	/** Background refetch for poll(): no overlay, rows stay on a failed tick. */
	onPoll: () => void;
	poll?: number;
	searchable?: string[];
	filters?: StructureNode[];
	filtersIn: "modal" | "inline" | "aside";
	filtersCollapsed?: boolean;
	tabs?: TableTab[];
	tabCounts?: Record<string, number>;
	pagination?: TablePaginationOptions;
	tableName: string;
	rowClick?: string;
	searchPlaceholder?: string;
	emptyState?: TableEmptyState;
	headerActions?: ActionConfig[];
	recordUrl?: boolean;
	recordUrlNewTab?: boolean;
	embedded?: boolean;
	searchInput?: boolean;
	columnToggle?: boolean;
	deferFilters?: boolean;
	filtersFormColumns?: number;
	filtersFormWidth?: ModalSize;
	groups?: TableGroupsConfig;
	saveCell?: (args: SaveCellArgs) => Promise<unknown>;
	/** Reorder column when reorderable() is declared; undefined otherwise. */
	reorderColumn?: string;
	/** POSTs the new id order; bound in TableBlock. */
	reorderRows?: (ids: string[]) => Promise<unknown>;
}

export function tableQueryStub(queryParams: ListQueryParams): TableController {
	return {
		rows: [],
		selectedIds: [],
		queryParams,
		refresh: () => {},
		setQuery: () => {},
	};
}
