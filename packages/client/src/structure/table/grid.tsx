/**
 * TableGrid — the <table>: sticky header (sort, select-all, reorder handle),
 * rows, empty state, reload overlay, and the optional drag-reorder context.
 */
import { DndContext } from "@dnd-kit/core";
import { restrictToParentElement, restrictToVerticalAxis } from "@dnd-kit/modifiers";
import { SortableContext, verticalListSortingStrategy } from "@dnd-kit/sortable";
import { type ReactNode, useRef } from "react";
import { cn } from "../../lib/cn";
import { useSectionFrameless } from "../../render/sectionChrome";
import { ReloadOverlay } from "../../ui/spinner";
import type { TableEmptyState, TableGroupsConfig } from "../tableBlock.types";
import type { TableColumn } from "../types";
import { EmptyState } from "./emptyState";
import { TableHead } from "./gridHead";
import { isSelected, readId, readSummaryValues, type SummaryValues } from "./normalize";
import { ReorderHint } from "./reorderHint";
import type { RowActionEntry } from "./rowActions";
import { GroupedRows } from "./rowGroups";
import { SortableRow } from "./sortableRow";
import { resolveStickyLayout, StickyColumnsProvider, useStickyOffsets } from "./stickyColumns";
import { hasSummaries, SummaryRow } from "./summaryRow";
import { TableRow } from "./tableRow";
import { useRowReorder } from "./useRowReorder";

// Re-export response/sort helpers from their home so existing importers
// (tableBlock + tests) keep working through the grid module.
export { normalizeRows, parseSortParam } from "./normalize";

type SaveCellArgs = { column: string; id: string; value: unknown };

interface TableGridProps {
	rows: Record<string, unknown>[];
	columns: TableColumn[];
	rowActions: RowActionEntry[];
	selectedIds: string[];
	onToggle: (id: string) => void;
	onSelectAll: (ids: string[]) => void;
	onClearSelection: () => void;
	hasBulk: boolean;
	hasRowActions: boolean;
	/** Currently applied sort, e.g. "title:asc" */
	sort?: string;
	onSort: (col: string, dir?: "asc" | "desc") => void;
	isReloading?: boolean;
	hasActiveFilters: boolean;
	onResetFilters: () => void;
	/** Name of a row action to trigger on row click. */
	rowClick?: string;
	saveCell?: (args: SaveCellArgs) => Promise<unknown>;
	/** Reorder column when the table declares reorderable(); undefined otherwise. */
	reorderColumn?: string;
	/** True only when reordering is currently allowed (no sort/filter/foreign tab). */
	reorderEnabled?: boolean;
	reorderRows?: (ids: string[]) => Promise<unknown>;
	onRefresh?: () => void;
	emptyState?: TableEmptyState;
	recordUrl?: boolean;
	recordUrlNewTab?: boolean;
	/** Partitions contiguous rows sharing a column's value under group headers. */
	groups?: TableGroupsConfig;
	/** localStorage key for the collapsed groups; omitted keeps them in memory only. */
	groupsStorageKey?: string;
	/** The grouped column as declared, so its header keeps its cell look while the column is hidden. */
	groupColumn?: TableColumn;
	/** Per-column search values, keyed by column name. */
	colSearchValues?: Record<string, string>;
	onColSearchChange?: (column: string, value: string) => void;
	/** Footer summaries over the whole query (Column::summarize()). */
	summaries?: SummaryValues;
}

export function TableGrid(props: TableGridProps) {
	const reorderFeature = Boolean(props.reorderColumn);
	const reorderActive = reorderFeature && Boolean(props.reorderEnabled);

	const reorder = useRowReorder({
		rows: props.rows,
		enabled: reorderActive,
		onRefresh: props.onRefresh,
		reorderRows: props.reorderRows,
	});

	// Only use the reorder hook's state-managed rows when reorder is actually
	// active; otherwise render props.rows directly to avoid a props-to-state lag.
	const rows = reorderActive ? reorder.rows : props.rows;
	const isEmpty = rows.length === 0;
	const allIds = rows.map((r) => readId(r)).filter((id): id is string => !!id);
	const allSelected = allIds.length > 0 && allIds.every((id) => props.selectedIds.includes(id));
	const someSelected = !allSelected && allIds.some((id) => props.selectedIds.includes(id));

	function handleSelectAll(checked: boolean) {
		if (checked) {
			props.onSelectAll(allIds);
		} else {
			props.onClearSelection();
		}
	}

	const colSpan =
		props.columns.length +
		(props.hasBulk ? 1 : 0) +
		(props.hasRowActions ? 1 : 0) +
		(reorderActive ? 1 : 0);

	// Grouping is v1-incompatible with drag-reorder (the group partition would
	// fight the optimistic drag order), so it's disabled whenever reorder is live.
	const groupsActive = Boolean(props.groups) && !reorderActive;

	const body = renderBody(rows, props, { isEmpty, groupsActive, reorderActive, colSpan });

	// Inside a card-variant section the card draws the frame — drop our own border.
	const frameless = useSectionFrameless();

	const containerRef = useRef<HTMLDivElement>(null);
	const tableRef = useRef<HTMLTableElement>(null);
	const sticky = resolveStickyLayout(props.columns, {
		reorder: reorderActive,
		bulk: props.hasBulk,
	});
	useStickyOffsets(containerRef, tableRef, sticky);

	// New-gen shape: container/table/body visuals come from the `cn-table*`
	// rules in `ui/presets/style-preset-*.css` (the preset layer sits below
	// utilities, so plain utility overrides win). Our deltas:
	// `relative` stays explicit (the reload overlay anchors to it), the
	// rounded border is ours and dropped when a card section draws the frame,
	// and the empty-state cell stays a plain <td> because `cn-table-cell`
	// forces `whitespace-nowrap`.
	const shell = (
		<div
			ref={containerRef}
			className={cn("cn-table-container relative", !frameless && "rounded-surface border")}
		>
			{/* Reload overlay sits below the sticky header (z-20 > overlay z-10). */}
			{props.isReloading && <ReloadOverlay testId="table-reloading-overlay" />}
			{reorderFeature && !reorderActive && <ReorderHint />}

			<table ref={tableRef} className="cn-table">
				<TableHead
					columns={props.columns}
					sort={props.sort}
					onSort={props.onSort}
					hasBulk={props.hasBulk}
					hasRowActions={props.hasRowActions}
					showReorderColumn={reorderActive}
					allSelected={allSelected}
					someSelected={someSelected}
					onSelectAll={handleSelectAll}
					colSearchValues={props.colSearchValues}
					onColSearchChange={props.onColSearchChange}
				/>
				<tbody className="cn-table-body">{body}</tbody>
				{props.summaries && !isEmpty && hasSummaries(props.columns) && (
					<tfoot>
						<SummaryRow
							columns={props.columns}
							values={props.summaries}
							leading={{ reorder: reorderActive, bulk: props.hasBulk }}
							hasRowActions={props.hasRowActions}
							variant="footer"
						/>
					</tfoot>
				)}
			</table>
		</div>
	);
	const pinned = <StickyColumnsProvider value={sticky}>{shell}</StickyColumnsProvider>;

	if (!reorderActive) {
		return pinned;
	}

	// DndContext wraps the table (not its <tbody>) so dnd-kit's hidden a11y
	// node never becomes an invalid direct child of <table>.
	return (
		<DndContext
			sensors={reorder.sensors}
			onDragEnd={reorder.onDragEnd}
			modifiers={[restrictToVerticalAxis, restrictToParentElement]}
		>
			<SortableContext items={allIds} strategy={verticalListSortingStrategy}>
				{pinned}
			</SortableContext>
		</DndContext>
	);
}

interface RenderBodyFlags {
	isEmpty: boolean;
	groupsActive: boolean;
	reorderActive: boolean;
	colSpan: number;
}

function renderBody(
	rows: Record<string, unknown>[],
	props: TableGridProps,
	flags: RenderBodyFlags,
): ReactNode {
	if (flags.isEmpty) {
		return (
			<tr>
				<td colSpan={flags.colSpan}>
					<EmptyState
						hasActiveFilters={props.hasActiveFilters}
						onReset={props.onResetFilters}
						config={props.emptyState}
					/>
				</td>
			</tr>
		);
	}
	if (flags.groupsActive && props.groups) {
		return renderGroupedRows(rows, props, flags.colSpan);
	}
	return rows.map((row) => renderRow(row, props, flags.reorderActive));
}

function renderRow(
	row: Record<string, unknown>,
	props: TableGridProps,
	reorderActive: boolean,
): ReactNode {
	const key = readId(row) ?? JSON.stringify(row);
	if (reorderActive) {
		return (
			<SortableRow
				key={key}
				row={row}
				columns={props.columns}
				rowActions={props.rowActions}
				selected={isSelected(props.selectedIds, row)}
				onToggle={props.onToggle}
				hasBulk={props.hasBulk}
				hasRowActions={props.hasRowActions}
				recordUrl={props.recordUrl}
				recordUrlNewTab={props.recordUrlNewTab}
				saveCell={props.saveCell}
			/>
		);
	}
	return (
		<TableRow
			key={key}
			row={row}
			columns={props.columns}
			rowActions={props.rowActions}
			recordUrl={props.recordUrl}
			recordUrlNewTab={props.recordUrlNewTab}
			selected={isSelected(props.selectedIds, row)}
			onToggle={props.onToggle}
			hasBulk={props.hasBulk}
			hasRowActions={props.hasRowActions}
			rowClick={props.rowClick}
			saveCell={props.saveCell}
		/>
	);
}

function renderGroupedRows(
	rows: Record<string, unknown>[],
	props: TableGridProps,
	colSpan: number,
): ReactNode {
	const columnName = props.groups?.column;
	if (!columnName) {
		return rows.map((row) => renderRow(row, props, false));
	}
	// The grouped column may be hidden (by the user or a narrow table): its
	// declaration still renders the header. One never displayed falls back to a
	// bare column, as plain text.
	const column = props.columns.find((c) => c.name === columnName) ??
		props.groupColumn ?? { name: columnName };
	return (
		<GroupedRows
			rows={rows}
			column={column}
			colSpan={colSpan}
			collapsible={props.groups?.collapsible === true || props.groups?.collapsed === true}
			collapsedByDefault={props.groups?.collapsed === true}
			storageKey={props.groupsStorageKey}
			renderRow={(row) => renderRow(row, props, false)}
			renderSummary={
				hasSummaries(props.columns)
					? (first, key) => renderGroupSummary(first, key, props)
					: undefined
			}
		/>
	);
}

/** Groups render only while reorder is off (`groupsActive`), so the row has no drag cell. */
function renderGroupSummary(
	first: Record<string, unknown>,
	key: string,
	props: TableGridProps,
): ReactNode {
	const values = readSummaryValues(first._groupSummary);
	if (!values) {
		return null;
	}
	return (
		<SummaryRow
			key={key}
			columns={props.columns}
			values={values}
			leading={{ reorder: false, bulk: props.hasBulk }}
			hasRowActions={props.hasRowActions}
			variant="group"
		/>
	);
}
