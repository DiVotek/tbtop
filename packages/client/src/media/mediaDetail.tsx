/**
 * MediaDetail — side panel / responsive dialog for a selected MediaItem.
 * Shows preview, inline name/alt editing, folder move, replace, delete.
 */
import { Trash2Icon, UploadIcon } from "lucide-react";
import { type ReactNode, useRef, useState } from "react";
import { toast } from "sonner";
import { isTabletopError } from "../data/envelope";
import { formatDayNumeric } from "../fields/dateValue";
import { OpenTagsForm } from "../fields/tagsOpen";
import { type Translate, useLocale, useTranslation } from "../i18n/i18n";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { ModalShell } from "../ui/modal-shell";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "../ui/select";
import { Textarea } from "../ui/textarea";
import { FilePreview } from "./filePreview";
import type { MediaFolder, MediaItem } from "./types";
import {
	deleteMediaItem,
	formatBytes,
	patchMediaItem,
	replaceMediaItem,
	useMediaClient,
} from "./useMediaApi";

interface MediaDetailProps {
	item: MediaItem | null;
	folders: MediaFolder[];
	onClose: () => void;
	onUpdated: (item: MediaItem) => void;
	onDeleted: (id: string) => void;
}

/**
 * A failed PATCH surfaces its message: field-level (422) errors first
 * (joined, since this dialog has no per-field error slots), then the
 * server envelope's own message when it's more than a bare status code
 * (e.g. a bodyless 500 decodes to "HTTP 500", not worth showing), then a
 * plain Error's message, falling back to a generic save-failed string.
 */
function saveErrorMessage(err: unknown, t: Translate): string {
	if (isTabletopError(err)) {
		const fieldMessages = err.fields ? Object.values(err.fields) : [];
		if (fieldMessages.length > 0) {
			return fieldMessages.join(" ");
		}
		if (err.message && !/^HTTP \d+$/.test(err.message)) {
			return err.message;
		}
	} else if (err instanceof Error && err.message) {
		return err.message;
	}
	return t("media.detail.save_failed", "Could not save file details");
}

export function MediaDetail({
	item,
	folders,
	onClose,
	onUpdated,
	onDeleted,
}: MediaDetailProps): ReactNode {
	if (!item) {
		return null;
	}

	return (
		<DetailShell
			key={item.id}
			item={item}
			folders={folders}
			onClose={onClose}
			onUpdated={onUpdated}
			onDeleted={onDeleted}
		/>
	);
}

// ─── DetailShell ──────────────────────────────────────────────────────────────
// Separate component so hooks aren't called conditionally in MediaDetail.

interface DetailShellProps {
	item: MediaItem;
	folders: MediaFolder[];
	onClose: () => void;
	onUpdated: (item: MediaItem) => void;
	onDeleted: (id: string) => void;
}

function DetailShell({
	item,
	folders,
	onClose,
	onUpdated,
	onDeleted,
}: DetailShellProps): ReactNode {
	const t = useTranslation();
	const { locale } = useLocale();
	const client = useMediaClient();

	const [name, setName] = useState(item.name);
	const [alt, setAlt] = useState(item.alt ?? "");
	const [description, setDescription] = useState(item.description ?? "");
	const [tags, setTags] = useState<string[]>(item.tags ?? []);
	const [folderId, setFolderId] = useState<string>(item.folderId ?? "__root__");
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const [confirmDelete, setConfirmDelete] = useState(false);
	const replaceRef = useRef<HTMLInputElement>(null);

	async function handleSave() {
		setBusy(true);
		setError(null);
		try {
			const updated = await patchMediaItem(client, item.id, {
				name: name.trim() || item.name,
				alt: alt.trim() === "" ? null : alt,
				description: description.trim() === "" ? null : description,
				tags,
				folderId: folderId === "__root__" ? null : folderId,
			});
			onUpdated(updated);
		} catch (err) {
			const message = saveErrorMessage(err, t);
			setError(message);
			// A modal-scoped paragraph is easy to miss (e.g. scrolled out of
			// view) — a toast makes a failed save impossible to mistake for
			// success, matching how form/action submits report errors.
			toast.error(message);
		} finally {
			setBusy(false);
		}
	}

	async function handleReplace(files: FileList | null) {
		const file = files?.[0];
		if (!file) {
			return;
		}
		setBusy(true);
		setError(null);
		try {
			const updated = await replaceMediaItem(client, item.id, file);
			// The replace endpoint rewrites the file and `name` only. Copying
			// persisted alt/description/tags/folder would wipe a dirty draft.
			setName(updated.name);
			onUpdated(updated);
		} catch (err) {
			setError(err instanceof Error ? err.message : t("state.error"));
		} finally {
			setBusy(false);
		}
	}

	async function handleDelete() {
		setBusy(true);
		setError(null);
		try {
			await deleteMediaItem(client, item.id);
			onDeleted(item.id);
			onClose();
		} catch (err) {
			setBusy(false);
			setError(err instanceof Error ? err.message : t("entity.delete.failed"));
		}
	}

	// The confirm takes the whole footer: beside Cancel/Save it overflowed the
	// dialog, worst in uk and on a phone.
	const footer = confirmDelete ? (
		<div
			className="flex w-full flex-col gap-2 text-sm sm:flex-row sm:items-center"
			data-testid="detail-delete-confirm"
		>
			<span className="min-w-0 flex-1 text-muted-foreground">
				{t("media.detail.delete_confirm")}
			</span>
			<div className="flex shrink-0 justify-end gap-2">
				<Button
					type="button"
					variant="ghost"
					size="sm"
					onClick={() => setConfirmDelete(false)}
					disabled={busy}
					autoFocus
					data-testid="detail-delete-cancel-btn"
				>
					{t("action.cancel")}
				</Button>
				<Button
					type="button"
					variant="destructive"
					size="sm"
					onClick={handleDelete}
					disabled={busy}
					data-testid="detail-delete-confirm-btn"
				>
					{t("action.delete")}
				</Button>
			</div>
		</div>
	) : (
		<>
			<Button
				type="button"
				variant="ghost"
				size="sm"
				className="text-destructive-text hover:text-destructive-text"
				onClick={() => setConfirmDelete(true)}
				disabled={busy}
				data-testid="detail-delete-btn"
			>
				<Trash2Icon className="mr-1.5 h-4 w-4" />
				{t("action.delete")}
			</Button>

			<div className="ml-auto flex gap-2">
				<Button type="button" variant="outline" size="sm" disabled={busy} onClick={onClose}>
					{t("action.cancel")}
				</Button>
				<Button
					type="button"
					size="sm"
					onClick={handleSave}
					disabled={busy}
					data-testid="detail-save-btn"
				>
					{t("action.save")}
				</Button>
			</div>
		</>
	);

	return (
		<ModalShell
			open={true}
			onOpenChange={(v) => !v && onClose()}
			title={t("media.detail.title")}
			size="sm"
			onlyDialog
			footer={footer}
			data-testid="media-detail"
		>
			{/* Preview */}
			<div className="flex items-center justify-center rounded-surface border bg-muted/40 p-4">
				<FilePreview item={item} />
			</div>

			{/* Metadata */}
			<dl className="grid grid-cols-2 gap-x-4 gap-y-1 text-sm">
				<dt className="text-muted-foreground">{t("media.detail.mime")}</dt>
				<dd className="truncate">{item.mime}</dd>
				<dt className="text-muted-foreground">{t("media.detail.size")}</dt>
				<dd>{formatBytes(item.size)}</dd>
				<dt className="text-muted-foreground">{t("media.detail.created")}</dt>
				<dd>{formatDayNumeric(new Date(item.createdAt), locale)}</dd>
			</dl>

			{/* Name */}
			<div className="flex flex-col gap-1.5">
				<label className="text-sm font-medium" htmlFor="detail-name">
					{t("media.detail.name")}
				</label>
				<Input
					id="detail-name"
					value={name}
					onChange={(e) => setName(e.target.value)}
					disabled={busy}
					data-testid="detail-name-input"
				/>
			</div>

			{/* Alt */}
			<div className="flex flex-col gap-1.5">
				<label className="text-sm font-medium" htmlFor="detail-alt">
					{t("media.detail.alt")}
				</label>
				<Textarea
					id="detail-alt"
					rows={2}
					value={alt}
					onChange={(e) => setAlt(e.target.value)}
					disabled={busy}
					data-testid="detail-alt-input"
				/>
			</div>

			{/* Description */}
			<div className="flex flex-col gap-1.5">
				<label className="text-sm font-medium" htmlFor="detail-description">
					{t("media.detail.description")}
				</label>
				<Textarea
					id="detail-description"
					rows={3}
					value={description}
					onChange={(e) => setDescription(e.target.value)}
					disabled={busy}
					data-testid="detail-description-input"
				/>
			</div>

			{/* Tags */}
			<div className="flex flex-col gap-1.5">
				<label className="text-sm font-medium" htmlFor="detail-tags">
					{t("media.detail.tags")}
				</label>
				<OpenTagsForm
					id="detail-tags"
					name="tags"
					value={tags}
					onChange={(next) => setTags(next ?? [])}
					disabled={busy}
				/>
			</div>

			{/* Move to folder */}
			<div className="flex flex-col gap-1.5">
				<label className="text-sm font-medium">{t("media.detail.move_to_folder")}</label>
				<Select value={folderId} onValueChange={setFolderId} disabled={busy}>
					<SelectTrigger data-testid="detail-folder-select">
						<SelectValue />
					</SelectTrigger>
					<SelectContent>
						<SelectItem value="__root__">{t("media.folder.all_files")}</SelectItem>
						{folders.map((f) => (
							<SelectItem key={f.id} value={f.id}>
								{f.name}
							</SelectItem>
						))}
					</SelectContent>
				</Select>
			</div>

			{error && (
				<p
					role="alert"
					className="text-sm text-destructive-text"
					data-testid="detail-error"
				>
					{error}
				</p>
			)}

			{/* Replace file */}
			<div>
				<Button
					type="button"
					variant="outline"
					size="sm"
					disabled={busy}
					onClick={() => replaceRef.current?.click()}
					data-testid="detail-replace-btn"
				>
					<UploadIcon className="mr-1.5 h-4 w-4" />
					{t("media.detail.replace")}
				</Button>
				<input
					ref={replaceRef}
					type="file"
					className="sr-only"
					onChange={(e) => handleReplace(e.target.files)}
					data-testid="detail-replace-input"
				/>
			</div>
		</ModalShell>
	);
}
