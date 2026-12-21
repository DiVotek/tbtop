import type { UploadOptions } from "../uploads/config";
import type { Bytes } from "../uploads/storage";
import { type MediaConfig, type ResolvedMedia, resolveMedia } from "./config";
import { download } from "./download";
import {
	deleteQuietly,
	diskNamed,
	type Incoming,
	type IngestEnv,
	MediaRefusal,
	type Stored,
	storeFile,
	variantPaths,
} from "./ingest";
import { type RegenerateResult, regenerateAll } from "./regenerate";
import { type MediaItem, mediaItem } from "./resource";
import { MEDIA_LINK_DISK, type MediaRow } from "./store";

export interface MediaAddOptions {
	/** null or undefined: the root. */
	folderId?: number | null;
	/** The library name; empty takes the file's (or the URL's) name. */
	name?: string | null;
	alt?: string | null;
}

const LIBRARIES = new WeakMap<MediaConfig, MediaLibrary>();

/**
 * The media library's one way in (MediaIngest): the admin's endpoints, MCP
 * and the host's own code share it. It checks no permission: the caller
 * authorizes first, as the library's routes do with `gate`.
 */
export class MediaLibrary {
	readonly config: ResolvedMedia;
	private readonly env: IngestEnv;

	/** The panel's library, one per config, or null when it configures none. */
	static for(config: UploadOptions & { media?: MediaConfig }): MediaLibrary | null {
		const media = config.media;
		if (media === undefined) {
			return null;
		}
		const library = LIBRARIES.get(media) ?? new MediaLibrary(media, config);
		LIBRARIES.set(media, library);
		return library;
	}

	constructor(config: MediaConfig, uploads: UploadOptions) {
		this.config = resolveMedia(config);
		this.env = { media: this.config, uploads };
	}

	get store() {
		return this.config.store;
	}

	/** Adds a file with an upload's checks: size, type on the content, SVG cleaning, variants. */
	async add(file: File | Incoming, options: MediaAddOptions = {}): Promise<MediaRow> {
		const incoming = file instanceof File ? await fromFile(file) : file;
		return this.create(incoming, options);
	}

	/** Downloads a URL into the library; a failed store is reported as download_failed. */
	async import(url: string, options: MediaAddOptions = {}): Promise<MediaRow> {
		const incoming = await download(this.config, url);
		return this.create(incoming, options).catch((error: unknown) => {
			throw error instanceof MediaRefusal && error.reason === "store_failed"
				? new MediaRefusal("download_failed", { cause: error })
				: error;
		});
	}

	/** Stores the new file first; the old one and its variants go only once the row points away from them. */
	async replace(row: MediaRow, file: File | Incoming): Promise<MediaRow> {
		const incoming = file instanceof File ? await fromFile(file) : file;
		const stored = await storeFile(this.env, incoming);
		const updated = await this.store
			.update(row.id, { ...stored, name: incoming.name })
			.catch(async (error: unknown) => {
				await this.discard(stored);
				throw error;
			});
		await this.deleteFiles(row);
		return updated ?? row;
	}

	/** Deletes the row, then its files: a stray file is harmless, a row without its file is not. */
	async remove(row: MediaRow): Promise<void> {
		await this.store.delete(row.id);
		await this.deleteFiles(row);
	}

	/** tbtop:media-regenerate: builds the variants rows lack (all of them with `force`). */
	regenerate(options: { profiles?: string[]; force?: boolean } = {}): Promise<RegenerateResult> {
		return regenerateAll(this.env, options);
	}

	/** A disk by its name in `disks`, null when it is not configured. */
	disk(name: string) {
		return diskNamed(this.env, name);
	}

	/** The wire MediaItem of a row. */
	item(row: MediaRow): MediaItem {
		return mediaItem(this.env, row);
	}

	private async create(incoming: Incoming, options: MediaAddOptions): Promise<MediaRow> {
		const stored = await storeFile(this.env, incoming);
		const values = {
			...stored,
			folderId: options.folderId ?? null,
			name: options.name ? options.name : incoming.name,
			alt: options.alt ?? null,
			description: null,
			tags: [],
		};
		return this.store.insert(values).catch(async (error: unknown) => {
			await this.discard(stored);
			throw error;
		});
	}

	private async discard(stored: Stored): Promise<void> {
		const disk = diskNamed(this.env, stored.disk);
		if (disk !== null) {
			await deleteQuietly(disk, [stored.path, ...variantPaths(stored.sizes)]);
		}
	}

	private async deleteFiles(row: MediaRow): Promise<void> {
		const disk = row.disk === MEDIA_LINK_DISK ? null : diskNamed(this.env, row.disk);
		if (disk !== null) {
			await deleteQuietly(disk, [row.path, ...variantPaths(row.sizes)]);
		}
	}
}

async function fromFile(file: File): Promise<Incoming> {
	const bytes = new Uint8Array(await file.arrayBuffer()) as Bytes;
	return { bytes, name: file.name, claimed: file.type };
}
