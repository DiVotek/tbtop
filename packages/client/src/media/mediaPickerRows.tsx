/**
 * Row visuals for MediaPickerForm's inline variant and multiple mode: a
 * thumbnail, the file name and a type · size · weight line, with the
 * actions on the right. Single and multiple share one row so both modes
 * look the same; multiple adds a drag handle and icon-only actions.
 */
import { useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { GripVertical, ImageIcon, ImagePlusIcon, RefreshCwIcon, Trash2Icon } from "lucide-react";
import type { CSSProperties, ReactNode } from "react";
import { useTranslation } from "../i18n/i18n";
import { cn } from "../lib/cn";
import { Button } from "../ui/button";
import { fileKindOf } from "./fileType";
import { MediaThumb } from "./mediaThumb";
import type { MediaItem } from "./types";
import { formatBytes } from "./useMediaApi";

const ROW = "flex min-h-14 items-center gap-3 rounded-surface border p-2";
const DASHED = "border-dashed border-muted-foreground/40";

/** "WEBP · 1600×1120 · 184 KB" — the dimensions only for images. */
export function mediaMeta(item: MediaItem): string {
	const parts = [fileKindOf(item.mime, item.name).ext];
	if (item.width && item.height) {
		parts.push(`${item.width}×${item.height}`);
	}
	parts.push(formatBytes(item.size));
	return parts.join(" · ");
}

export function RowThumb({ item }: { item: MediaItem }): ReactNode {
	return (
		<div className="flex size-12 shrink-0 items-center justify-center overflow-hidden rounded-surface-sm bg-muted">
			<MediaThumb item={item} imgTestId={`media-preview-img-${item.id}`} />
		</div>
	);
}

function RowText({ item, nameTestId }: { item: MediaItem; nameTestId?: string }): ReactNode {
	return (
		<div className="min-w-0 flex-1">
			<div
				className="truncate text-sm font-medium"
				title={item.name}
				data-testid={nameTestId}
			>
				{item.name}
			</div>
			<div className="truncate text-xs text-muted-foreground">{mediaMeta(item)}</div>
		</div>
	);
}

/** Empty single field: a dashed row whose button opens the picker. */
export function MediaEmptyRow(props: {
	name: string;
	onOpen: () => void;
	disabled?: boolean;
}): ReactNode {
	const t = useTranslation();
	return (
		<div className={cn(ROW, DASHED)} data-testid={`media-picker-empty-${props.name}`}>
			<div className="flex size-12 shrink-0 items-center justify-center rounded-surface-sm bg-muted text-muted-foreground">
				<ImageIcon className="size-5" />
			</div>
			<div
				className="min-w-0 flex-1 truncate text-sm text-muted-foreground"
				data-testid={`media-picker-name-${props.name}`}
			>
				{t("media.picker.no_selection")}
			</div>
			<Button
				type="button"
				variant="outline"
				size="sm"
				disabled={props.disabled}
				onClick={props.onOpen}
				data-testid={`media-picker-choose-${props.name}`}
			>
				<ImagePlusIcon className="size-4" />
				{t("media.picker.choose")}
			</Button>
		</div>
	);
}

/** Filled single field: thumbnail, name, meta, Replace and a trash button. */
export function MediaSingleRow(props: {
	name: string;
	item?: MediaItem;
	onOpen: () => void;
	onClear: () => void;
	disabled?: boolean;
}): ReactNode {
	const t = useTranslation();
	return (
		<div className={ROW} data-testid={`media-picker-selected-${props.name}`}>
			{props.item ? (
				<>
					<RowThumb item={props.item} />
					<RowText item={props.item} nameTestId={`media-picker-name-${props.name}`} />
				</>
			) : (
				<div
					className="h-12 min-w-0 flex-1"
					data-testid={`media-picker-name-${props.name}`}
				/>
			)}
			<Button
				type="button"
				variant="outline"
				size="sm"
				disabled={props.disabled}
				onClick={props.onOpen}
				data-testid={`media-picker-choose-${props.name}`}
			>
				<RefreshCwIcon className="size-4" />
				{t("media.picker.replace")}
			</Button>
			<Button
				type="button"
				variant="ghost"
				size="icon-sm"
				className="text-destructive hover:text-destructive"
				disabled={props.disabled}
				onClick={props.onClear}
				aria-label={t("media.picker.clear")}
				data-testid={`media-picker-clear-${props.name}`}
			>
				<Trash2Icon className="size-4" />
			</Button>
		</div>
	);
}

interface ListRowProps {
	item: MediaItem;
	onReplace: () => void;
	onRemove: () => void;
	disabled?: boolean;
}

/** One selected file in multiple mode. */
export function MediaListRow(props: ListRowProps): ReactNode {
	return <ListRowContent {...props} />;
}

export function SortableMediaListRow(props: ListRowProps): ReactNode {
	const t = useTranslation();
	const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
		id: props.item.id,
		disabled: props.disabled,
	});
	const style: CSSProperties = {
		transform: CSS.Transform.toString(transform),
		transition,
		opacity: isDragging ? 0.5 : undefined,
	};
	return (
		<ListRowContent
			{...props}
			containerRef={setNodeRef}
			style={style}
			dragHandle={
				<button
					type="button"
					className="flex cursor-grab touch-none items-center text-muted-foreground active:cursor-grabbing disabled:pointer-events-none disabled:opacity-50"
					aria-label={t("field.upload.reorder")}
					data-testid={`media-preview-drag-handle-${props.item.id}`}
					disabled={props.disabled}
					{...attributes}
					{...listeners}
				>
					<GripVertical className="size-4" />
				</button>
			}
		/>
	);
}

function ListRowContent(
	props: ListRowProps & {
		containerRef?: (node: HTMLElement | null) => void;
		style?: CSSProperties;
		dragHandle?: ReactNode;
	},
): ReactNode {
	const t = useTranslation();
	const { item } = props;
	return (
		<div
			ref={props.containerRef}
			style={props.style}
			className={cn(ROW, "bg-background")}
			data-testid={`media-preview-${item.id}`}
		>
			{props.dragHandle}
			<RowThumb item={item} />
			<RowText item={item} />
			{!props.disabled && (
				<>
					<Button
						type="button"
						variant="ghost"
						size="icon-sm"
						onClick={props.onReplace}
						aria-label={t("media.picker.replace_item").replace("{label}", item.name)}
						data-testid={`media-preview-replace-${item.id}`}
					>
						<RefreshCwIcon className="size-4" />
					</Button>
					<Button
						type="button"
						variant="ghost"
						size="icon-sm"
						className="text-destructive hover:text-destructive"
						onClick={props.onRemove}
						aria-label={t("field.select.remove").replace("{label}", item.name)}
						data-testid={`media-preview-remove-${item.id}`}
					>
						<Trash2Icon className="size-4" />
					</Button>
				</>
			)}
		</div>
	);
}
