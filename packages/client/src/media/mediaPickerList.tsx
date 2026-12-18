/**
 * Multiple-mode body of MediaPickerForm: the selected files as rows, a
 * dashed "Add" row, and — when collapsible — a header with the first
 * thumbnails, the file count and total size that folds the rows away.
 */
import { closestCenter, DndContext, type DragEndEvent, type useSensors } from "@dnd-kit/core";
import { restrictToParentElement } from "@dnd-kit/modifiers";
import { SortableContext, verticalListSortingStrategy } from "@dnd-kit/sortable";
import { ChevronDownIcon, PlusIcon } from "lucide-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "../i18n/i18n";
import { cn } from "../lib/cn";
import { Button } from "../ui/button";
import { MediaListRow, SortableMediaListRow } from "./mediaPickerRows";
import { MediaThumb } from "./mediaThumb";
import type { MediaItem } from "./types";
import { formatBytes } from "./useMediaApi";

const STACKED = 3;

export interface MediaPickerListProps {
	name: string;
	items: MediaItem[];
	reorderable: boolean;
	collapsible: boolean;
	collapsed: boolean;
	disabled?: boolean;
	sensors: ReturnType<typeof useSensors>;
	onDragEnd: (event: DragEndEvent) => void;
	onAdd: () => void;
	onReplace: (id: string) => void;
	onRemove: (id: string) => void;
}

export function MediaPickerList(props: MediaPickerListProps): ReactNode {
	const [open, setOpen] = useState(!props.collapsed);
	const withHeader = props.collapsible && props.items.length > 0;
	const showRows = !withHeader || open;
	return (
		<div className="flex flex-col gap-2">
			{withHeader && (
				<CollapseHeader {...props} open={open} onToggle={() => setOpen((v) => !v)} />
			)}
			{showRows && props.items.length > 0 && <Rows {...props} />}
			{showRows && <AddRow name={props.name} onAdd={props.onAdd} disabled={props.disabled} />}
		</div>
	);
}

function AddRow(props: { name: string; onAdd: () => void; disabled?: boolean }): ReactNode {
	const t = useTranslation();
	return (
		<button
			type="button"
			onClick={props.onAdd}
			disabled={props.disabled}
			className="flex min-h-14 w-full items-center justify-center gap-2 rounded-surface border border-dashed border-muted-foreground/40 text-sm font-medium text-muted-foreground transition-colors hover:bg-muted/50 hover:text-foreground disabled:cursor-not-allowed disabled:opacity-50"
			data-testid={`media-picker-choose-${props.name}`}
		>
			<PlusIcon className="size-4" />
			{t("media.picker.add")}
		</button>
	);
}

function Rows(props: MediaPickerListProps): ReactNode {
	const rows = props.items.map((item) => {
		const Row = props.reorderable ? SortableMediaListRow : MediaListRow;
		return (
			<Row
				key={item.id}
				item={item}
				disabled={props.disabled}
				onReplace={() => props.onReplace(item.id)}
				onRemove={() => props.onRemove(item.id)}
			/>
		);
	});
	if (!props.reorderable) {
		return <div className="flex flex-col gap-2">{rows}</div>;
	}
	return (
		<DndContext
			sensors={props.sensors}
			collisionDetection={closestCenter}
			onDragEnd={props.onDragEnd}
			modifiers={[restrictToParentElement]}
		>
			<SortableContext
				items={props.items.map((item) => item.id)}
				strategy={verticalListSortingStrategy}
			>
				<div className="flex flex-col gap-2">{rows}</div>
			</SortableContext>
		</DndContext>
	);
}

function CollapseHeader(
	props: MediaPickerListProps & { open: boolean; onToggle: () => void },
): ReactNode {
	const t = useTranslation();
	const total = props.items.reduce((sum, item) => sum + item.size, 0);
	const extra = props.items.length - STACKED;
	return (
		<div className="flex min-h-14 items-center gap-3 rounded-surface border p-2 pl-3">
			<button
				type="button"
				onClick={props.onToggle}
				aria-expanded={props.open}
				className="flex min-w-0 flex-1 items-center gap-3 text-left"
				data-testid={`media-picker-toggle-${props.name}`}
			>
				<span className="flex shrink-0">
					{props.items.slice(0, STACKED).map((item, index) => (
						<span
							key={item.id}
							className={cn(
								"flex size-8 items-center justify-center overflow-hidden rounded-surface-sm border-2 border-background bg-muted",
								index > 0 && "-ml-2",
							)}
						>
							<MediaThumb item={item} />
						</span>
					))}
					{extra > 0 && (
						<span className="-ml-2 flex size-8 items-center justify-center rounded-surface-sm border-2 border-background bg-muted text-[11px] text-muted-foreground">
							+{extra}
						</span>
					)}
				</span>
				<span className="min-w-0">
					<span className="block truncate text-sm font-medium">
						{t("media.picker.count").replace("{count}", String(props.items.length))}
					</span>
					<span className="block text-xs text-muted-foreground">
						{formatBytes(total)}
					</span>
				</span>
			</button>
			{!props.open && !props.disabled && (
				<Button
					type="button"
					variant="outline"
					size="sm"
					onClick={props.onAdd}
					data-testid={`media-picker-choose-${props.name}`}
				>
					<PlusIcon className="size-4" />
					{t("media.picker.add_short")}
				</Button>
			)}
			<Button
				type="button"
				variant="ghost"
				size="icon-sm"
				onClick={props.onToggle}
				aria-label={t(props.open ? "media.picker.collapse" : "media.picker.expand")}
				aria-expanded={props.open}
			>
				<ChevronDownIcon
					className={cn("size-4 transition-transform", props.open && "rotate-180")}
				/>
			</Button>
		</div>
	);
}
