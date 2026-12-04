/**
 * SortableRow — a drag-reorderable TableRow. Calls useSortable for the row id,
 * forwards setNodeRef + transform/transition to the row's <tr>, and renders a
 * leading drag-handle <td> that carries the dnd-kit activator listeners.
 */
import { useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { GripVertical } from "lucide-react";
import type { CSSProperties } from "react";
import { useTranslation } from "../../i18n/i18n";
import { cn } from "../../lib/cn";
import type { TableColumn } from "../types";
import { readId } from "./normalize";
import type { RowActionEntry } from "./rowActions";
import { useStickyCell } from "./stickyColumns";
import { TableRow } from "./tableRow";

type SaveCellArgs = { column: string; id: string; value: unknown };

// rowClick is intentionally absent: a reorderable table does not support
// row-click actions, so it is never forwarded to TableRow. Record URLs are
// forwarded: drag starts only from the handle, and dnd-kit swallows the click
// that ends a drag, so the record link and row navigation stay safe.
interface SortableRowProps {
	row: Record<string, unknown>;
	columns: TableColumn[];
	rowActions: RowActionEntry[];
	selected: boolean;
	onToggle: (id: string) => void;
	hasBulk: boolean;
	hasRowActions: boolean;
	recordUrl?: boolean;
	recordUrlNewTab?: boolean;
	saveCell?: (args: SaveCellArgs) => Promise<unknown>;
}

export function SortableRow(props: SortableRowProps) {
	const t = useTranslation();
	const id = readId(props.row) ?? "";
	const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
		id,
	});

	const style: CSSProperties = {
		transform: CSS.Transform.toString(transform),
		transition,
		opacity: isDragging ? 0.5 : undefined,
	};

	const pin = useStickyCell("reorder");
	const handle = (
		<td
			className={cn("cn-table-cell w-8", pin.className)}
			style={pin.style}
			data-sticky-edge={pin["data-sticky-edge"]}
		>
			<button
				type="button"
				className="flex cursor-grab touch-none items-center rounded-surface-sm text-muted-foreground outline-none focus-visible:ring-2 focus-visible:ring-ring/50 active:cursor-grabbing"
				aria-label={t("table.reorder_handle", "Reorder row")}
				data-testid={`reorder-handle-${id}`}
				{...attributes}
				{...listeners}
			>
				<GripVertical className="size-4" />
			</button>
		</td>
	);

	return (
		<TableRow
			row={props.row}
			columns={props.columns}
			rowActions={props.rowActions}
			selected={props.selected}
			onToggle={props.onToggle}
			hasBulk={props.hasBulk}
			hasRowActions={props.hasRowActions}
			recordUrl={props.recordUrl}
			recordUrlNewTab={props.recordUrlNewTab}
			saveCell={props.saveCell}
			dragRef={setNodeRef}
			dragStyle={style}
			leadingCell={handle}
		/>
	);
}
