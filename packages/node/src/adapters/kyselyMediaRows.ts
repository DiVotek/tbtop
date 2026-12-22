import type { FolderRow, MediaRow, MediaValues } from "../server/media/store";

type Row = Record<string, unknown>;

/** Laravel's `Y-m-d H:i:s`, UTC. */
export const now = () => new Date().toISOString().slice(0, 19).replace("T", " ");
const parse = (stamp: unknown) => {
	if (stamp instanceof Date) {
		return stamp;
	}
	return typeof stamp === "string"
		? new Date(`${stamp.replace(" ", "T").replace(/Z?$/, "Z")}`)
		: null;
};
const json = <T>(text: unknown, fallback: T): T => {
	if (typeof text !== "string") {
		return (text as T | null) ?? fallback;
	}
	try {
		return (JSON.parse(text) as T | null) ?? fallback;
	} catch {
		return fallback;
	}
};
const num = (value: unknown) => (value === null || value === undefined ? null : Number(value));
export const like = (text: string) =>
	`%${text.toLowerCase().replaceAll(/[%_!]/g, (c) => `!${c}`)}%`;

export function decode(row: Row): MediaRow {
	return {
		id: Number(row.id),
		folderId: num(row.folder_id),
		name: String(row.name),
		disk: String(row.disk),
		path: String(row.path),
		mime: String(row.mime),
		size: Number(row.size),
		width: num(row.width),
		height: num(row.height),
		sizes: json(row.sizes, {}),
		alt: (row.alt as string | null) ?? null,
		description: (row.description as string | null) ?? null,
		tags: json(row.tags, []),
		createdAt: parse(row.created_at),
		updatedAt: parse(row.updated_at),
	};
}

const COLUMNS: [keyof MediaValues, string][] = [
	["folderId", "folder_id"],
	["name", "name"],
	["disk", "disk"],
	["path", "path"],
	["mime", "mime"],
	["size", "size"],
	["width", "width"],
	["height", "height"],
	["sizes", "sizes"],
	["alt", "alt"],
	["description", "description"],
	["tags", "tags"],
];

export function encode(values: Partial<MediaValues>): Row {
	const out: Row = {};
	for (const [key, column] of COLUMNS) {
		if (key in values) {
			const value = values[key];
			out[column] = key === "sizes" || key === "tags" ? JSON.stringify(value) : value;
		}
	}
	return out;
}

export const folder = (row: Row): FolderRow => ({
	id: Number(row.id),
	name: String(row.name),
	parentId: num(row.parent_id),
});
