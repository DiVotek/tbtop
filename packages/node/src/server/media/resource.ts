import { diskNamed, type IngestEnv } from "./ingest";
import { type FolderRow, MEDIA_LINK_DISK, type MediaRow } from "./store";

/** The wire MediaItem the client renders (MediaResource::toItem). */
export interface MediaItem {
	id: number;
	name: string;
	folderId: number | null;
	mime: string;
	size: number;
	width: number | null;
	height: number | null;
	url: string;
	sizes: Record<string, { url: string; width: number; height: number; mime: string }>;
	alt: string | null;
	description: string | null;
	tags: string[];
	createdAt: string;
}

/** A linked row's URL, or "" when it is not http(s). */
const linkUrl = (url: string) => (/^https?:\/\//i.test(url) ? url : "");

/** Laravel's toIso8601String() in UTC: `2026-12-21T13:30:39+00:00`. */
const iso = (date: Date | null) =>
	date === null ? "" : `${date.toISOString().slice(0, 19)}+00:00`;

export function mediaItem(env: IngestEnv, row: MediaRow): MediaItem {
	const disk = row.disk === MEDIA_LINK_DISK ? null : diskNamed(env, row.disk);
	const url = (path: string) => {
		if (row.disk === MEDIA_LINK_DISK) {
			return linkUrl(path);
		}
		return disk === null ? "" : disk.url(path);
	};
	const sizes = Object.fromEntries(
		Object.entries(row.sizes).map(([name, v]) => [
			name,
			{ url: url(v.path), width: v.width, height: v.height, mime: v.mime },
		]),
	);
	return {
		id: row.id,
		name: row.name,
		folderId: row.folderId,
		mime: row.mime,
		size: row.size,
		width: row.width,
		height: row.height,
		url: url(row.path),
		sizes,
		alt: row.alt,
		description: row.description,
		tags: row.tags,
		createdAt: iso(row.createdAt),
	};
}

export const folderItem = (folder: FolderRow) => ({
	id: folder.id,
	name: folder.name,
	parentId: folder.parentId,
});
