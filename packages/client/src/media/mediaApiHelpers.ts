/**
 * Non-hook media API helpers — upload, import, patch, replace, delete, fetch,
 * folder CRUD — plus pure utilities shared across media components.
 */
import type { useClient } from "../data/client";
import { isTabletopError } from "../data/envelope";
import type { MediaFolder, MediaItem, MediaListResponse } from "./types";

// ─── API helpers (non-hook) ────────────────────────────────────────────────────

/**
 * The PHP MediaResource serialises ids as integers while the client contract
 * declares them as strings; form values always arrive as strings. Normalise
 * every API response at the boundary so id comparisons never mix types.
 */
export function normalizeMediaItem(raw: unknown): MediaItem {
	const item = raw as MediaItem;
	return {
		...item,
		id: String(item.id),
		folderId: item.folderId == null ? null : String(item.folderId),
	};
}

export function normalizeMediaFolder(raw: unknown): MediaFolder {
	const folder = raw as MediaFolder;
	return {
		...folder,
		id: String(folder.id),
		parentId: folder.parentId == null ? null : String(folder.parentId),
	};
}

/**
 * Normalise item and child-folder ids in a list payload; malformed payloads
 * pass through unchanged.
 */
export function normalizeMediaListResponse(raw: unknown): MediaListResponse {
	const data = raw as MediaListResponse;
	if (!Array.isArray(data?.data)) {
		return data;
	}
	return {
		...data,
		data: data.data.map(normalizeMediaItem),
		...(Array.isArray(data.folders) ? { folders: data.folders.map(normalizeMediaFolder) } : {}),
	};
}

interface UploadItemInput {
	file: File;
	folderId: string | null;
	onProgress?: (loaded: number, total: number) => void;
}

export async function uploadMediaItem(
	client: ReturnType<typeof useClient>,
	input: UploadItemInput,
): Promise<MediaItem> {
	const fd = new FormData();
	fd.append("file", input.file);
	if (input.folderId !== null) {
		fd.append("folderId", input.folderId);
	}
	return normalizeMediaItem(
		await client.upload("/media/upload", fd, { onProgress: input.onProgress }),
	);
}

interface ImportUrlInput {
	url: string;
	name?: string;
	folderId: string | null;
}

export async function importMediaUrl(
	client: ReturnType<typeof useClient>,
	input: ImportUrlInput,
): Promise<MediaItem> {
	const body: Record<string, string> = { url: input.url };
	if (input.name) {
		body.name = input.name;
	}
	if (input.folderId !== null) {
		body.folderId = input.folderId;
	}
	return normalizeMediaItem(await client.post("/media/import-url", body));
}

interface PatchItemInput {
	name?: string;
	alt?: string | null;
	description?: string | null;
	tags?: string[];
	folderId?: string | null;
}

export async function patchMediaItem(
	client: ReturnType<typeof useClient>,
	id: string,
	patch: PatchItemInput,
): Promise<MediaItem> {
	return normalizeMediaItem(await client.patch(`/media/${id}`, patch));
}

export async function replaceMediaItem(
	client: ReturnType<typeof useClient>,
	id: string,
	file: File,
): Promise<MediaItem> {
	const fd = new FormData();
	fd.append("file", file);
	return normalizeMediaItem(await client.upload(`/media/${id}/replace`, fd));
}

export async function deleteMediaItem(
	client: ReturnType<typeof useClient>,
	id: string,
): Promise<void> {
	await client.delete(`/media/${id}`);
}

export async function fetchMediaItem(
	client: ReturnType<typeof useClient>,
	id: string,
): Promise<MediaItem> {
	return normalizeMediaItem(await client.get(`/media/${id}`));
}

export async function createFolder(
	client: ReturnType<typeof useClient>,
	name: string,
	parentId: string | null,
): Promise<MediaFolder> {
	const body: Record<string, string> = { name };
	if (parentId !== null) {
		body.parentId = parentId;
	}
	return normalizeMediaFolder(await client.post("/media/folders", body));
}

export async function renameFolder(
	client: ReturnType<typeof useClient>,
	id: string,
	name: string,
): Promise<MediaFolder> {
	return normalizeMediaFolder(await client.patch(`/media/folders/${id}`, { name }));
}

export async function deleteFolder(
	client: ReturnType<typeof useClient>,
	id: string,
): Promise<void> {
	await client.delete(`/media/folders/${id}`);
}

// ─── Utilities ────────────────────────────────────────────────────────────────

export function extractMessage(err: unknown, fallback: string): string {
	// The data client throws a plain TabletopError object for a non-2xx response.
	if (isTabletopError(err) && err.message) {
		return err.message;
	}
	if (err instanceof Error) {
		return err.message;
	}
	if (typeof err === "string") {
		return err;
	}
	return fallback;
}

export function formatBytes(bytes: number): string {
	if (bytes < 1024) {
		return `${bytes} B`;
	}
	const kb = (bytes / 1024).toFixed(1);
	// Compare the rounded value so 1023.96 KB rolls over to "1.0 MB".
	if (Number(kb) < 1024) {
		return `${kb} KB`;
	}
	return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function isImageMime(mime: string): boolean {
	return mime.startsWith("image/");
}
