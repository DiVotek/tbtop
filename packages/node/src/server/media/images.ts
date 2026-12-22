import type { Bytes } from "../uploads/storage";
import type { MediaProfile } from "./config";

/** One encoded variant. */
export interface EncodedImage {
	bytes: Bytes;
	width: number;
	height: number;
	mime: string;
	ext: string;
}

/**
 * Decoding, resizing and encoding for the library's variants (GD in PHP):
 * `sharpMedia(sharp)` on Bun/Node, or a Workers image service.
 */
export interface MediaImages {
	/**
	 * The profile's variant of a raster image, turned upright by its EXIF
	 * orientation; null when it cannot decode the image. A format it cannot
	 * encode falls back to PNG.
	 */
	variant(bytes: Bytes, profile: MediaProfile): Promise<EncodedImage | null>;
}

/** Decode ceiling (ImageEncoder::MAX_DECODE_PIXELS): a larger image keeps its size but gets no variants. */
export const MAX_DECODE_PIXELS = 40_000_000;

const u16 = (b: Uint8Array, at: number, little = false) =>
	little ? (b[at] ?? 0) | ((b[at + 1] ?? 0) << 8) : ((b[at] ?? 0) << 8) | (b[at + 1] ?? 0);
const u24le = (b: Uint8Array, at: number) => u16(b, at, true) | ((b[at + 2] ?? 0) << 16);
const u32 = (b: Uint8Array, at: number, little = false) =>
	little
		? u16(b, at, true) + u16(b, at + 2, true) * 0x10000
		: u16(b, at) * 0x10000 + u16(b, at + 2);
const ascii = (b: Uint8Array, from: number, to: number) =>
	String.fromCharCode(...b.subarray(from, to));

type Size = { width: number; height: number };

/**
 * A raster image's displayed width and height, read from its header
 * (getimagesize): sides swapped for a JPEG whose EXIF turns it a quarter.
 * Null for anything else (SVG, PDF…).
 */
export function imageSize(bytes: Uint8Array): Size | null {
	const size = rawSize(bytes);
	if (size === null || size.width < 1 || size.height < 1) {
		return null;
	}
	const turned = exifOrientation(bytes) >= 5;
	return turned ? { width: size.height, height: size.width } : size;
}

function rawSize(b: Uint8Array): Size | null {
	if (ascii(b, 1, 4) === "PNG" && ascii(b, 12, 16) === "IHDR") {
		return { width: u32(b, 16), height: u32(b, 20) };
	}
	if (ascii(b, 0, 4) === "GIF8") {
		return { width: u16(b, 6, true), height: u16(b, 8, true) };
	}
	if (ascii(b, 0, 2) === "BM") {
		return { width: u32(b, 18, true), height: Math.abs(u32(b, 22, true) | 0) };
	}
	if (ascii(b, 0, 4) === "RIFF" && ascii(b, 8, 12) === "WEBP") {
		return webpSize(b);
	}
	return b[0] === 0xff && b[1] === 0xd8 ? jpegSize(b) : null;
}

function webpSize(b: Uint8Array): Size | null {
	const chunk = ascii(b, 12, 16);
	if (chunk === "VP8X") {
		return { width: u24le(b, 24) + 1, height: u24le(b, 27) + 1 };
	}
	if (chunk === "VP8L") {
		const bits = u32(b, 21, true);
		return { width: (bits & 0x3fff) + 1, height: ((bits >>> 14) & 0x3fff) + 1 };
	}
	if (chunk === "VP8 ") {
		return { width: u16(b, 26, true) & 0x3fff, height: u16(b, 28, true) & 0x3fff };
	}
	return null;
}

/** SOF0–SOF15, minus DHT (C4), JPG (C8) and DAC (CC). */
const isFrame = (marker: number) =>
	marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker);

function jpegSize(b: Uint8Array): Size | null {
	for (const { marker, at } of segments(b)) {
		if (isFrame(marker)) {
			return { width: u16(b, at + 7), height: u16(b, at + 5) };
		}
	}
	return null;
}

/** A JPEG's marker segments up to the image data. */
function* segments(b: Uint8Array): Generator<{ marker: number; at: number; size: number }> {
	let at = 2;
	while (at + 4 <= b.length && b[at] === 0xff) {
		const marker = b[at + 1] ?? 0;
		const size = u16(b, at + 2);
		if (marker === 0xda || size < 2) {
			return;
		}
		yield { marker, at, size };
		at += 2 + size;
	}
}

/** A JPEG's EXIF orientation (tag 0x0112), 1 for anything else. */
export function exifOrientation(b: Uint8Array): number {
	if (b[0] !== 0xff || b[1] !== 0xd8) {
		return 1;
	}
	for (const { marker, at, size } of segments(b)) {
		if (marker === 0xe1 && size >= 8 && ascii(b, at + 4, at + 10) === "Exif\0\0") {
			return tiffOrientation(b.subarray(at + 10, Math.min(b.length, at + 2 + size)));
		}
	}
	return 1;
}

function tiffOrientation(tiff: Uint8Array): number {
	const order = ascii(tiff, 0, 2);
	if (tiff.length < 8 || (order !== "II" && order !== "MM")) {
		return 1;
	}
	const little = order === "II";
	const ifd = u32(tiff, 4, little);
	const count = ifd + 2 <= tiff.length ? u16(tiff, ifd, little) : 0;
	for (let i = 0; i < count; i++) {
		const entry = ifd + 2 + i * 12;
		if (entry + 12 > tiff.length) {
			return 1;
		}
		if (u16(tiff, entry, little) === 0x0112) {
			const value = u16(tiff, entry + 8, little);
			return value >= 1 && value <= 8 ? value : 1;
		}
	}
	return 1;
}
