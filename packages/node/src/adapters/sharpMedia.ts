import type { MediaProfile } from "../server/media/config";
import type { EncodedImage, MediaImages } from "../server/media/images";
import type { Bytes } from "../server/uploads/storage";

type Raw = { width: number; height: number; channels: 1 | 2 | 3 | 4 };

/** The slice of sharp's API the variants need. */
interface SharpChain {
	rotate(): SharpChain;
	raw(): SharpChain;
	extract(region: { left: number; top: number; width: number; height: number }): SharpChain;
	resize(width: number, height: number, options: { fit: "fill" }): SharpChain;
	webp(options: { quality: number }): SharpChain;
	jpeg(options: { quality: number }): SharpChain;
	png(): SharpChain;
	toBuffer(options: { resolveWithObject: true }): Promise<{ data: Uint8Array; info: Raw }>;
}
type SharpMediaLike = (input: Uint8Array, options?: { raw: Raw }) => SharpChain;

const ENCODINGS = {
	webp: { mime: "image/webp", ext: "webp", quality: 80 },
	jpeg: { mime: "image/jpeg", ext: "jpg", quality: 82 },
	png: { mime: "image/png", ext: "png", quality: 0 },
} as const;

/** Box size and centred crop of a profile (ImageSizes::contain/cover): never upscaled. */
export function variantBox(width: number, height: number, profile: MediaProfile) {
	if (profile.fit === "cover" && profile.height !== null) {
		const [boxW, boxH] = [profile.width, profile.height];
		let [cropW, cropH] = [width, Math.floor((width * boxH) / boxW)];
		if (cropH > height) {
			[cropW, cropH] = [Math.floor((height * boxW) / boxH), height];
		}
		[cropW, cropH] = [Math.max(cropW, 1), Math.max(cropH, 1)];
		const [outW, outH] = cropW > boxW ? [boxW, boxH] : [cropW, Math.min(boxH, cropH)];
		const crop = {
			left: Math.floor((width - cropW) / 2),
			top: Math.floor((height - cropH) / 2),
		};
		return { crop: { ...crop, width: cropW, height: cropH }, width: outW, height: outH };
	}
	const heightScale = profile.height === null ? 1 : profile.height / height;
	const scale = Math.min(profile.width / width, heightScale, 1);
	return {
		crop: null,
		width: Math.max(Math.round(width * scale), 1),
		height: Math.max(Math.round(height * scale), 1),
	};
}

/**
 * Media library variants on sharp (libvips), Bun and Node only:
 * `createAdmin({ media: { images: sharpMedia((await import("sharp")).default), … } })`.
 * The image is turned upright by its EXIF orientation first; quality
 * defaults to PHP's (WebP 80, JPEG 82).
 */
export function sharpMedia(sharp: SharpMediaLike): MediaImages {
	return {
		variant: (bytes, profile) => variant(sharp, bytes, profile).catch(() => null),
	};
}

async function variant(
	sharp: SharpMediaLike,
	bytes: Bytes,
	profile: MediaProfile,
): Promise<EncodedImage> {
	const upright = await sharp(bytes).rotate().raw().toBuffer({ resolveWithObject: true });
	const box = variantBox(upright.info.width, upright.info.height, profile);
	let chain = sharp(upright.data, { raw: upright.info });
	if (box.crop !== null) {
		chain = chain.extract(box.crop);
	}
	chain = chain.resize(box.width, box.height, { fit: "fill" });
	const encoding = ENCODINGS[profile.format];
	const quality = profile.quality ?? encoding.quality;
	const encoded = profile.format === "png" ? chain.png() : chain[profile.format]({ quality });
	const out = await encoded.toBuffer({ resolveWithObject: true });
	return {
		bytes: new Uint8Array(out.data) as Bytes,
		width: out.info.width,
		height: out.info.height,
		mime: encoding.mime,
		ext: encoding.ext,
	};
}
