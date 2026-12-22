import type { UploadOptions } from "../uploads/config";
import { allowsMime, sniffMime } from "../uploads/mime";
import type { Bytes, Disk } from "../uploads/storage";
import { cleanSvg, extension, hashName } from "../uploads/store";
import type { MediaProfile, ResolvedMedia } from "./config";
import { imageSize, MAX_DECODE_PIXELS, type MediaImages } from "./images";
import type { MediaValues, MediaVariant } from "./store";
import { svgNamed } from "./svg";

/** Why a file was refused: the suffix of a media.errors.* message, plus store_failed (no user copy). */
export type RefusalReason =
	| "mime_not_allowed"
	| "file_too_large"
	| "svg_invalid"
	| "blocked_url"
	| "download_failed"
	| "store_failed";

/** A file the library refused (MediaIngestException); `reason` keys its message under media.errors. */
export class MediaRefusal extends Error {
	constructor(
		readonly reason: RefusalReason,
		options?: { cause?: unknown },
	) {
		super(`Media refused: ${reason}`, options);
	}
}

const storeFailed = (cause: unknown) => new MediaRefusal("store_failed", { cause });

/** A file on its way into the library. */
export interface Incoming {
	bytes: Bytes;
	name: string;
	/** The type the client or the server claims; the content decides when it can be sniffed. */
	claimed: string;
}

/** A file written to the disk with its variants. */
export type Stored = Pick<
	MediaValues,
	"disk" | "path" | "mime" | "size" | "width" | "height" | "sizes"
>;

export interface IngestEnv {
	media: ResolvedMedia;
	uploads: UploadOptions;
}

export function diskNamed(env: IngestEnv, name: string): Disk | null {
	return env.uploads.disks?.[name] ?? null;
}

/** Size and type checked on the content, SVG sanitized; a disguised .svg is refused. */
async function vet(env: IngestEnv, file: Incoming): Promise<{ bytes: Bytes; mime: string }> {
	if (file.bytes.byteLength > env.media.maxSize) {
		throw new MediaRefusal("file_too_large");
	}
	const mime = sniffMime(file.bytes, file.claimed).split(";")[0]?.trim().toLowerCase() ?? "";
	if (!allowsMime(mime, env.media.accept)) {
		throw new MediaRefusal("mime_not_allowed");
	}
	if (mime !== "image/svg+xml") {
		if (svgNamed(file.name)) {
			throw new MediaRefusal("svg_invalid");
		}
		return { bytes: file.bytes, mime };
	}
	const clean = await cleanSvg(file.bytes, env.uploads);
	if (clean === null) {
		throw new MediaRefusal("svg_invalid");
	}
	return { bytes: clean, mime };
}

/** Vets the file and writes it with its variants; a failure leaves nothing on the disk. */
export async function storeFile(env: IngestEnv, file: Incoming): Promise<Stored> {
	const { bytes, mime } = await vet(env, file);
	const disk = diskNamed(env, env.media.disk);
	if (disk === null) {
		throw storeFailed(new Error(`Media disk "${env.media.disk}" is not configured.`));
	}
	const path = `tbtop-media/${hashName()}.${extension(file, mime)}`;
	await disk.put(path, bytes, { contentType: mime }).catch((error: unknown) => {
		throw storeFailed(error);
	});
	const size = mime.startsWith("image/") && mime !== "image/svg+xml" ? imageSize(bytes) : null;
	const stored = { disk: env.media.disk, path, mime, size: bytes.byteLength, sizes: {} };
	try {
		const sizes = await writeVariants(env, { disk, bytes, path }, env.media.profiles);
		return { ...stored, width: size?.width ?? null, height: size?.height ?? null, sizes };
	} catch (error) {
		await deleteQuietly(disk, [path]);
		throw storeFailed(error);
	}
}

interface Original {
	disk: Disk;
	bytes: Bytes;
	path: string;
}

/**
 * A resized copy per profile next to the original (dir/stem-profile.ext); a
 * width-only profile no narrower than the image is skipped. A failed write
 * deletes the variants already written.
 */
export async function writeVariants(
	env: IngestEnv,
	original: Original,
	profiles: MediaProfile[],
): Promise<Record<string, MediaVariant>> {
	const size = imageSize(original.bytes);
	const images = env.media.images;
	if (images === undefined || size === null || size.width * size.height > MAX_DECODE_PIXELS) {
		return {};
	}
	const out: Record<string, MediaVariant> = {};
	const stem = original.path.replace(/\.[^./]*$/, "");
	const fits = (p: MediaProfile) => p.height !== null || size.width > p.width;
	try {
		for (const profile of profiles.filter(fits)) {
			const variant = await writeVariant(images, { ...original, path: stem }, profile);
			Object.assign(out, variant === null ? {} : { [profile.name]: variant });
		}
	} catch (error) {
		await deleteQuietly(original.disk, variantPaths(out));
		throw error;
	}
	return out;
}

/** One profile's variant at `{stem}-{profile}.{ext}`; null when the image does not decode. */
async function writeVariant(
	images: MediaImages,
	original: Original,
	profile: MediaProfile,
): Promise<MediaVariant | null> {
	const encoded = await images.variant(original.bytes, profile);
	if (encoded === null) {
		return null;
	}
	const path = `${original.path}-${profile.name}.${encoded.ext}`;
	await original.disk.put(path, encoded.bytes, { contentType: encoded.mime });
	return { path, width: encoded.width, height: encoded.height, mime: encoded.mime };
}

export const variantPaths = (sizes: Record<string, MediaVariant>) =>
	Object.values(sizes).map((variant) => variant.path);

/** Best effort: a cleanup after a failure must not hide the failure. */
export async function deleteQuietly(disk: Disk, paths: string[]): Promise<void> {
	for (const path of paths.filter((p) => p !== "")) {
		await disk.delete(path).catch(() => null);
	}
}
