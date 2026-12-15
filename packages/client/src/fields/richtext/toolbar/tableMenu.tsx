import "../lexicalCore";
import { useLexicalComposerContext } from "@lexical/react/LexicalComposerContext";
import type { TableCellNode } from "@lexical/table";
import {
	$deleteTableColumnAtSelection,
	$deleteTableRowAtSelection,
	$getTableNodeFromLexicalNodeOrThrow,
	$getTableRowNodeFromTableCellNodeOrThrow,
	$insertTableColumnAtSelection,
	$insertTableRowAtSelection,
	$isTableCellNode,
	INSERT_TABLE_COMMAND,
	TableCellHeaderStates,
} from "@lexical/table";
import { $findMatchingParent } from "@lexical/utils";
import { $getSelection, $isRangeSelection, type LexicalEditor } from "lexical";
import { Table } from "lucide-react";
import { useTranslation } from "../../../i18n/i18n";
import { Button } from "../../../ui/button";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuSeparator,
	DropdownMenuTrigger,
} from "../../../ui/dropdown-menu";

/** A new table: three by three with a header row, the shape most content starts from. */
export function insertTable(editor: LexicalEditor) {
	editor.dispatchCommand(INSERT_TABLE_COMMAND, {
		rows: "3",
		columns: "3",
		includeHeaders: { rows: true, columns: false },
	});
}

/** Runs fn on the table cell under the caret; no-op outside a table. */
function inCell(editor: LexicalEditor, fn: (cell: TableCellNode) => void) {
	editor.update(() => {
		const cell = cellAtCaret();
		if (cell) {
			fn(cell);
		}
	});
}

function cellAtCaret(): TableCellNode | null {
	const selection = $getSelection();
	if (!$isRangeSelection(selection)) {
		return null;
	}
	const cell = $findMatchingParent(selection.anchor.getNode(), $isTableCellNode);
	return $isTableCellNode(cell) ? cell : null;
}

/** Flips the header state of every cell in the caret's row. */
function toggleHeaderRow(editor: LexicalEditor) {
	inCell(editor, (cell) => {
		const row = $getTableRowNodeFromTableCellNodeOrThrow(cell);
		const isHeader = (cell.getHeaderStyles() & TableCellHeaderStates.ROW) !== 0;
		for (const child of row.getChildren()) {
			if ($isTableCellNode(child)) {
				child.setHeaderStyles(
					isHeader ? TableCellHeaderStates.NO_STATUS : TableCellHeaderStates.ROW,
					TableCellHeaderStates.ROW,
				);
			}
		}
	});
}

function deleteTable(editor: LexicalEditor) {
	inCell(editor, (cell) => $getTableNodeFromLexicalNodeOrThrow(cell).remove());
}

/**
 * The toolbar's table button: inserts a table, and edits rows and columns of
 * the table under the caret. Row and column items are disabled outside a table;
 * inserting is disabled inside one (nested tables are off).
 */
export function TableMenu({ inTable }: { inTable: boolean }) {
	const t = useTranslation();
	const [editor] = useLexicalComposerContext();
	const edit = (fn: () => void) => () => editor.update(fn);

	const rowItems = [
		{ label: "table_row_above", run: edit(() => $insertTableRowAtSelection(false)) },
		{ label: "table_row_below", run: edit(() => $insertTableRowAtSelection(true)) },
		{ label: "table_column_left", run: edit(() => $insertTableColumnAtSelection(false)) },
		{ label: "table_column_right", run: edit(() => $insertTableColumnAtSelection(true)) },
		{ label: "table_header_row", run: () => toggleHeaderRow(editor) },
	];
	const deleteItems = [
		{ label: "table_delete_row", run: edit(() => $deleteTableRowAtSelection()) },
		{ label: "table_delete_column", run: edit(() => $deleteTableColumnAtSelection()) },
		{ label: "table_delete", run: () => deleteTable(editor) },
	];

	return (
		<DropdownMenu>
			<DropdownMenuTrigger asChild>
				<Button
					type="button"
					variant="ghost"
					size="icon"
					title={t("field.richtext.table")}
					aria-label={t("field.richtext.table")}
					data-active={inTable ? "" : undefined}
					data-testid="richtext-table-menu"
					className="text-muted-foreground [&_svg]:size-[18px] data-[active]:bg-muted data-[active]:text-foreground"
				>
					<Table />
				</Button>
			</DropdownMenuTrigger>
			<DropdownMenuContent align="start">
				<DropdownMenuItem disabled={inTable} onSelect={() => insertTable(editor)}>
					{t("field.richtext.table_insert")}
				</DropdownMenuItem>
				<DropdownMenuSeparator />
				{rowItems.map((item) => (
					<DropdownMenuItem key={item.label} disabled={!inTable} onSelect={item.run}>
						{t(`field.richtext.${item.label}`)}
					</DropdownMenuItem>
				))}
				<DropdownMenuSeparator />
				{deleteItems.map((item) => (
					<DropdownMenuItem
						key={item.label}
						disabled={!inTable}
						variant="destructive"
						onSelect={item.run}
					>
						{t(`field.richtext.${item.label}`)}
					</DropdownMenuItem>
				))}
			</DropdownMenuContent>
		</DropdownMenu>
	);
}
