/** One stored conversion, as PHP keeps it in `sizes`. */
export interface MediaVariant {
	path: string;
	width: number;
	height: number;
	mime: string;
}

/** A `tbtop_media` row, decoded. */
export interface MediaRow {
	id: number;
	folderId: number | null;
	name: string;
	/** The disk's name; `url` (MEDIA_LINK_DISK) is a row whose path and variants are absolute URLs. */
	disk: string;
	path: string;
	mime: string;
	size: number;
	width: number | null;
	height: number | null;
	sizes: Record<string, MediaVariant>;
	alt: string | null;
	description: string | null;
	tags: string[];
	createdAt: Date | null;
	updatedAt: Date | null;
}

export interface FolderRow {
	id: number;
	name: string;
	parentId: number | null;
}

/** The disk of a row that points at files stored elsewhere (Media::LINK_DISK). */
export const MEDIA_LINK_DISK = "url";

export type MediaValues = Omit<MediaRow, "id" | "createdAt" | "updatedAt">;

export interface MediaListQuery {
	/** null: the root. */
	folderId: number | null;
	/** Case-insensitive substring of the name, `%` and `_` literal. */
	search: string;
	sort: "name" | "size" | "created_at";
	dir: "asc" | "desc";
	offset: number;
	limit: number;
}

/**
 * Where the library's rows live. `deleteFolder` checks emptiness and deletes
 * in one transaction, so nothing lands in the folder between the two.
 */
export interface MediaStore {
	list(query: MediaListQuery): Promise<{ rows: MediaRow[]; total: number }>;
	find(id: number): Promise<MediaRow | null>;
	insert(values: MediaValues): Promise<MediaRow>;
	update(id: number, values: Partial<MediaValues>): Promise<MediaRow | null>;
	delete(id: number): Promise<void>;
	/** Raster images (not SVG, not linked) with an id above `after`, by id: regenerate's batches. */
	rasterAfter(after: number, limit: number): Promise<MediaRow[]>;
	/** By name; `parentId` undefined lists every folder, null the root's. */
	folders(parentId?: number | null): Promise<FolderRow[]>;
	findFolder(id: number): Promise<FolderRow | null>;
	insertFolder(values: Omit<FolderRow, "id">): Promise<FolderRow>;
	updateFolder(id: number, values: Partial<Omit<FolderRow, "id">>): Promise<FolderRow | null>;
	deleteFolder(id: number): Promise<"deleted" | "not_empty" | "missing">;
}

/** True for a row the regenerator rebuilds: a raster image on a real disk. */
export const isRaster = (row: MediaRow) =>
	row.mime.startsWith("image/") && row.mime !== "image/svg+xml" && row.disk !== MEDIA_LINK_DISK;

const byName = (a: FolderRow, b: FolderRow) => a.name.localeCompare(b.name) || a.id - b.id;

function compare(a: MediaRow, b: MediaRow, sort: MediaListQuery["sort"]): number {
	if (sort === "name") {
		return a.name.localeCompare(b.name) || a.id - b.id;
	}
	if (sort === "size") {
		return a.size - b.size || a.id - b.id;
	}
	return (a.createdAt?.getTime() ?? 0) - (b.createdAt?.getTime() ?? 0) || a.id - b.id;
}

const clone = <T>(value: T): T => structuredClone(value);

/** In-process store for tests and demos. */
export function memoryMedia(): MemoryMedia {
	return new MemoryMedia();
}

export class MemoryMedia implements MediaStore {
	readonly rows: MediaRow[] = [];
	readonly folderRows: FolderRow[] = [];
	private nextId = 1;
	private nextFolder = 1;

	async list(q: MediaListQuery) {
		const needle = q.search.toLowerCase();
		const matching = this.rows
			.filter((r) => r.folderId === q.folderId && r.name.toLowerCase().includes(needle))
			.sort((a, b) => (q.dir === "asc" ? 1 : -1) * compare(a, b, q.sort));
		return {
			rows: matching.slice(q.offset, q.offset + q.limit).map(clone),
			total: matching.length,
		};
	}

	async find(id: number) {
		const row = this.rows.find((r) => r.id === id);
		return row === undefined ? null : clone(row);
	}

	async insert(values: MediaValues) {
		const now = new Date();
		const row = { ...clone(values), id: this.nextId++, createdAt: now, updatedAt: now };
		this.rows.push(row);
		return clone(row);
	}

	async update(id: number, values: Partial<MediaValues>) {
		const row = this.rows.find((r) => r.id === id);
		if (row === undefined) {
			return null;
		}
		Object.assign(row, clone(values), { updatedAt: new Date() });
		return clone(row);
	}

	async delete(id: number) {
		const at = this.rows.findIndex((r) => r.id === id);
		if (at >= 0) {
			this.rows.splice(at, 1);
		}
	}

	async rasterAfter(after: number, limit: number) {
		return this.rows
			.filter((r) => r.id > after && isRaster(r))
			.sort((a, b) => a.id - b.id)
			.slice(0, limit)
			.map(clone);
	}

	async folders(parentId?: number | null) {
		return this.folderRows
			.filter((f) => parentId === undefined || f.parentId === parentId)
			.sort(byName)
			.map(clone);
	}

	async findFolder(id: number) {
		const folder = this.folderRows.find((f) => f.id === id);
		return folder === undefined ? null : clone(folder);
	}

	async insertFolder(values: Omit<FolderRow, "id">) {
		const folder = { ...values, id: this.nextFolder++ };
		this.folderRows.push(folder);
		return clone(folder);
	}

	async updateFolder(id: number, values: Partial<Omit<FolderRow, "id">>) {
		const folder = this.folderRows.find((f) => f.id === id);
		if (folder === undefined) {
			return null;
		}
		Object.assign(folder, values);
		return clone(folder);
	}

	async deleteFolder(id: number) {
		const at = this.folderRows.findIndex((f) => f.id === id);
		if (at < 0) {
			return "missing" as const;
		}
		const used =
			this.rows.some((r) => r.folderId === id) ||
			this.folderRows.some((f) => f.parentId === id);
		if (used) {
			return "not_empty" as const;
		}
		this.folderRows.splice(at, 1);
		return "deleted" as const;
	}
}
