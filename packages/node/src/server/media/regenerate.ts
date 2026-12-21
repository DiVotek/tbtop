import type { Bytes } from "../uploads/storage";
import type { MediaProfile } from "./config";
import { imageSize, MAX_DECODE_PIXELS } from "./images";
import { deleteQuietly, diskNamed, type IngestEnv, variantPaths, writeVariants } from "./ingest";
import { MEDIA_LINK_DISK, type MediaRow } from "./store";

/** What a regenerate run did; `failed` are rows it could not process, with why. */
export interface RegenerateResult {
	media: number;
	variants: number;
	failed: { id: number; path: string; error: unknown }[];
}

function selectProfiles(all: MediaProfile[], only: string[]): MediaProfile[] {
	const names = all.map((p) => p.name);
	const unknown = only.filter((name) => !names.includes(name));
	if (unknown.length > 0) {
		throw new Error(
			`Unknown profile(s): ${unknown.join(", ")}. Configured: ${names.join(", ")}.`,
		);
	}
	return only.length === 0 ? all : all.filter((p) => only.includes(p.name));
}

/**
 * MediaRegenerator over every raster row, in id batches of 100: SVG, linked
 * rows and originals that are missing or not decodable are skipped.
 */
export async function regenerateAll(
	env: IngestEnv,
	options: { profiles?: string[]; force?: boolean },
): Promise<RegenerateResult> {
	const profiles = selectProfiles(env.media.profiles, options.profiles ?? []);
	const out: RegenerateResult = { media: 0, variants: 0, failed: [] };
	for (let after = 0, batch: MediaRow[] = []; ; ) {
		batch = await env.media.store.rasterAfter(after, 100);
		if (batch.length === 0) {
			return out;
		}
		for (const row of batch) {
			after = row.id;
			const job = { env, row, profiles, force: options.force === true };
			const written = await regenerate(job).catch((error: unknown) => {
				out.failed.push({ id: row.id, path: row.path, error });
				return 0;
			});
			out.media += written > 0 ? 1 : 0;
			out.variants += written;
		}
	}
}

interface Job {
	env: IngestEnv;
	row: MediaRow;
	profiles: MediaProfile[];
	force: boolean;
}

/** The original's bytes and upright size when the row has variants to build; else null. */
async function original({ env, row, profiles, force }: Job) {
	const wanted = profiles.filter((p) => force || row.sizes[p.name] === undefined);
	const disk = row.disk === MEDIA_LINK_DISK ? null : diskNamed(env, row.disk);
	const idle = wanted.length === 0 || disk === null || env.media.images === undefined;
	const blob = idle ? null : await disk.get(row.path);
	if (disk === null || blob === null) {
		return null;
	}
	const bytes = new Uint8Array(await blob.arrayBuffer()) as Bytes;
	const size = imageSize(bytes);
	const decodable = size !== null && size.width * size.height <= MAX_DECODE_PIXELS;
	return decodable ? { disk, bytes, size, wanted } : null;
}

/**
 * Writes the variants the row lacks (every one with `force`), saves the merged
 * sizes and the upright width and height; with `force`, old files the new set
 * no longer names are deleted. Returns the number written.
 */
async function regenerate(job: Job): Promise<number> {
	const source = await original(job);
	if (source === null) {
		return 0;
	}
	const { env, row } = job;
	const { disk, bytes, size, wanted } = source;
	const written = await writeVariants(env, { disk, bytes, path: row.path }, wanted);
	// A failed variant keeps its old file; one too wide for the image goes.
	const tooWide = (p: MediaProfile) => p.height === null && size.width <= p.width;
	const gone = new Set(wanted.filter(tooWide).map((p) => p.name));
	const isWanted = (name: string) => written[name] !== undefined || gone.has(name);
	const kept = Object.fromEntries(Object.entries(row.sizes).filter(([name]) => !isWanted(name)));
	const fresh = variantPaths(written);
	try {
		await env.media.store.update(row.id, {
			sizes: { ...kept, ...written },
			width: size.width,
			height: size.height,
		});
	} catch (error) {
		// A file the row still names was overwritten in place; only new paths go.
		const old = variantPaths(row.sizes);
		await deleteQuietly(
			disk,
			fresh.filter((path) => !old.includes(path)),
		);
		throw error;
	}
	const replaced = Object.entries(row.sizes).filter(([name]) => isWanted(name));
	await deleteQuietly(
		disk,
		replaced.map(([, v]) => v.path).filter((path) => !fresh.includes(path)),
	);
	return Object.keys(written).length;
}
