import { DndContext, type DragEndEvent, PointerSensor, useSensor, useSensors } from "@dnd-kit/core";
import { restrictToParentElement, restrictToVerticalAxis } from "@dnd-kit/modifiers";
import { arrayMove, SortableContext, verticalListSortingStrategy } from "@dnd-kit/sortable";
import { useCallback, useMemo, useRef, useState } from "react";
import { errorMessage } from "../data/envelope";
import type { UploadRow } from "../data/upload";
import { useTranslation } from "../i18n/i18n";
import type { UploadTask, UploadTaskStatus } from "../media/types";
import { UploadProgressList } from "../media/uploadProgressList";
import { useImageCrop } from "./crop/useImageCrop";
import type { FieldFormProps } from "./fieldProps";
import { UploadPicker } from "./uploadPicker";
import { UploadSortableItem, UploadStaticItem } from "./uploadSortableItem";
import {
	exceedsMaxSize,
	runUpload,
	type UploadOptionsBag,
	type UploadValue,
	useUploadDependencies,
} from "./uploadUtils";

function normalizeItem(item: UploadValue | string): UploadValue {
	return typeof item === "string" ? { path: item, url: "" } : item;
}

function toArray(value: UploadValue | UploadValue[] | string | string[] | null): UploadValue[] {
	if (!value) {
		return [];
	}
	if (Array.isArray(value)) {
		return value.map(normalizeItem);
	}
	return [normalizeItem(value)];
}

function itemId(item: UploadValue, index: number): string {
	return `${index}-${item.path || item.url}`;
}

export function UploadMultiForm({
	id,
	name,
	value,
	onChange,
	onBlur,
	disabled,
	invalid,
	describedBy,
	options,
}: FieldFormProps<UploadValue | UploadValue[] | string | string[], UploadOptionsBag>) {
	const t = useTranslation();
	const { ctx, client } = useUploadDependencies();
	const opts = useMemo(() => options ?? {}, [options]);
	const { cropFile, dialog } = useImageCrop(opts.image?.crop);

	const items = toArray(value);
	const canAddMore = !opts.maxFiles || items.length < opts.maxFiles;

	const valueRef = useRef(value);
	valueRef.current = value;

	const [tasks, setTasks] = useState<UploadTask[]>([]);
	const [error, setError] = useState<string | null>(null);
	const uploading = tasks.some(
		(task) => task.status === "uploading" || task.status === "pending",
	);

	const uploadFiles = useCallback(
		async (files: File[]) => {
			if (files.length === 0) {
				return;
			}
			setError(null);

			const remaining = opts.maxFiles
				? opts.maxFiles - toArray(valueRef.current).length
				: files.length;
			const batch = Array.from(files).slice(0, Math.max(0, remaining));
			if (batch.length === 0) {
				return;
			}

			const stamp = Date.now();
			const newTasks: UploadTask[] = batch.map((file, i) => ({
				id: `${stamp}-${i}-${file.name}`,
				name: file.name,
				status: "pending" as UploadTaskStatus,
				pct: 0,
			}));
			setTasks((prev) => [...prev, ...newTasks]);

			for (let i = 0; i < batch.length; i++) {
				const picked = batch[i];
				const task = newTasks[i];
				if (!picked || !task) {
					continue;
				}
				const file = await cropFile(picked);
				if (!file) {
					setTasks((prev) => prev.filter((row) => row.id !== task.id));
					continue;
				}

				if (exceedsMaxSize(opts, file)) {
					patchTask(setTasks, task.id, { status: "error" });
					setError(t("field.upload.tooLarge", "File exceeds the maximum size"));
					continue;
				}

				patchTask(setTasks, task.id, { status: "uploading", pct: 0 });
				try {
					const row: UploadRow = await runUpload({ opts, ctx, client, file });
					patchTask(setTasks, task.id, { status: "done", pct: 100 });
					const latest = toArray(valueRef.current);
					const next = [...latest, row];
					valueRef.current = next;
					onChange(next);
				} catch (err) {
					patchTask(setTasks, task.id, { status: "error" });
					setError(errorMessage(err, t("state.error")));
				}
			}
		},
		[opts, ctx, client, t, onChange, cropFile],
	);

	const handleRemove = (index: number) => {
		if (disabled) {
			return;
		}
		const next = items.filter((_, i) => i !== index);
		onChange(next.length > 0 ? next : null);
	};

	const handleDragEnd = (event: DragEndEvent) => {
		if (disabled) {
			return;
		}
		const { active, over } = event;
		if (!over || active.id === over.id) {
			return;
		}
		const oldIndex = items.findIndex((item, i) => itemId(item, i) === active.id);
		const newIndex = items.findIndex((item, i) => itemId(item, i) === over.id);
		if (oldIndex === -1 || newIndex === -1) {
			return;
		}
		onChange(arrayMove(items, oldIndex, newIndex));
	};

	const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 8 } }));
	const sortableIds = items.map((item, i) => itemId(item, i));
	const reorderable = opts.reorderable === true;

	const itemList = items.map((item, i) => {
		const iid = itemId(item, i);
		const remove = () => handleRemove(i);
		return reorderable ? (
			<UploadSortableItem
				key={iid}
				item={item}
				itemId={iid}
				disabled={disabled}
				onRemove={remove}
			/>
		) : (
			<UploadStaticItem
				key={iid}
				item={item}
				itemId={iid}
				disabled={disabled}
				onRemove={remove}
			/>
		);
	});

	return (
		<div className="space-y-3">
			{dialog}
			{items.length > 0 && reorderable ? (
				<DndContext
					sensors={sensors}
					onDragEnd={handleDragEnd}
					modifiers={[restrictToVerticalAxis, restrictToParentElement]}
				>
					<SortableContext items={sortableIds} strategy={verticalListSortingStrategy}>
						<div className="flex flex-col gap-2">{itemList}</div>
					</SortableContext>
				</DndContext>
			) : null}
			{items.length > 0 && !reorderable ? (
				<div className="flex flex-col gap-2">{itemList}</div>
			) : null}

			<UploadProgressList tasks={tasks.filter((task) => task.status !== "done")} />

			{canAddMore ? (
				<UploadPicker
					id={id ?? name}
					name={name}
					accept={opts.accept}
					multiple
					busy={uploading}
					disabled={disabled}
					error={error}
					onBlur={onBlur}
					invalid={invalid}
					describedBy={describedBy}
					onFiles={uploadFiles}
				/>
			) : null}
		</div>
	);
}

type SetTasks = React.Dispatch<React.SetStateAction<UploadTask[]>>;

function patchTask(setTasks: SetTasks, id: string, patch: Partial<UploadTask>): void {
	setTasks((prev) => prev.map((task) => (task.id === id ? { ...task, ...patch } : task)));
}
