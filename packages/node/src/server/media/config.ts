import type { MediaImages } from "./images";
import type { MediaStore } from "./store";

/** One `profiles` entry: `[width, height?]`, or the long form with its own encoding and fit. */
export type MediaProfileInput =
	| [number]
	| [number, number]
	| {
			width: number;
			height?: number;
			format?: MediaFormat;
			quality?: number;
			/** `contain` (default) fits inside the box; `cover` fills it, cropping around the centre. */
			fit?: "contain" | "cover";
	  };

export type MediaFormat = "webp" | "jpeg" | "png";

/** The media library (config `tbtop-admin.media` + mediaGate() in PHP). */
export interface MediaConfig {
	/** Where rows live: `memoryMedia()` or `kyselyMedia(db)` on Laravel's tbtop_media tables. */
	store: MediaStore;
	/** The disk files go to, by its name in `disks`; default `public`. */
	disk?: string;
	/** MIME globs; default PHP's list, `[]` allows all. HTML and the XML family are always refused. */
	accept?: string[];
	/** The largest file in bytes, for every way in; default 10 MiB. */
	maxSize?: number;
	/** The encoding a profile does not set; quality undefined is the encoder default. */
	conversions?: { format?: MediaFormat; quality?: number };
	/** Variants made for every raster image; default thumb 320×320 and sm/md/lg srcset widths. */
	profiles?: Record<string, MediaProfileInput>;
	/** Resizing and encoding (`sharpMedia(sharp)`); without it images get dimensions but no variants. */
	images?: MediaImages;
	/** The ability (`can`) every media call needs; unset leaves the API open to every panel user. */
	gate?: string;
	/** URL import: host globs (`*.example.com`, none = any public host) and a timeout in seconds. */
	urlImport?: { allowedHosts?: string[]; timeout?: number };
	/** Downloads a URL import; the default reaches public addresses only, no redirects. */
	fetch?: (url: string, init: { signal: AbortSignal }) => Promise<Response>;
}

export interface MediaProfile {
	name: string;
	width: number;
	/** null: a width-only (srcset) profile, skipped for an image no wider than `width`. */
	height: number | null;
	format: MediaFormat;
	quality: number | null;
	fit: "contain" | "cover";
}

export const DEFAULT_MEDIA_ACCEPT = [
	"image/*",
	"application/pdf",
	"text/*",
	"application/msword",
	"application/vnd.openxmlformats-officedocument.wordprocessingml.document",
	"application/vnd.ms-excel",
	"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
	"application/zip",
	"audio/*",
	"video/*",
];

export const DEFAULT_MEDIA_PROFILES: Record<string, MediaProfileInput> = {
	thumb: [320, 320],
	sm: [640],
	md: [1024],
	lg: [1600],
};

const FORMATS = ["webp", "jpeg", "png"];

/** The config with its defaults filled in; a bad profile throws at startup, as PHP's ConversionProfile. */
export interface ResolvedMedia {
	store: MediaStore;
	disk: string;
	accept: string[];
	maxSize: number;
	profiles: MediaProfile[];
	images: MediaImages | undefined;
	gate: string | undefined;
	allowedHosts: string[];
	timeoutMs: number;
	fetch: MediaConfig["fetch"];
}

export function resolveMedia(config: MediaConfig): ResolvedMedia {
	const { gate, urlImport = {}, conversions = {} } = config;
	if (gate !== undefined && (gate === "" || /[\s,]/.test(gate))) {
		throw new Error(`media.gate needs a plain ability name, got "${gate}".`);
	}
	const profiles = Object.entries(config.profiles ?? DEFAULT_MEDIA_PROFILES);
	return {
		disk: "public",
		accept: DEFAULT_MEDIA_ACCEPT,
		maxSize: 10 * 1024 * 1024,
		...defined({ disk: config.disk, accept: config.accept, maxSize: config.maxSize }),
		store: config.store,
		profiles: profiles.map(([name, entry]) => profile(name, entry, conversions)),
		images: config.images,
		gate,
		allowedHosts: urlImport.allowedHosts ?? [],
		timeoutMs: (urlImport.timeout ?? 30) * 1000,
		fetch: config.fetch,
	};
}

const defined = <T extends object>(values: T): Partial<T> =>
	Object.fromEntries(Object.entries(values).filter(([, v]) => v !== undefined)) as Partial<T>;

function profile(
	name: string,
	entry: MediaProfileInput,
	defaults: NonNullable<MediaConfig["conversions"]>,
): MediaProfile {
	const long = Array.isArray(entry) ? { width: entry[0], height: entry[1] } : entry;
	const fail = (why: string) => new Error(`Media profile '${name}': ${why}`);
	const positive = (n: unknown) => Number.isInteger(n) && (n as number) >= 1;
	if (!positive(long.width) || (long.height !== undefined && !positive(long.height))) {
		throw fail("needs a positive integer width and, if set, height.");
	}
	const out: MediaProfile = {
		name,
		width: long.width,
		height: long.height ?? null,
		...encoding(Array.isArray(entry) ? { width: entry[0] } : entry, defaults),
	};
	const problem = encodingProblem(out);
	if (problem !== null) {
		throw fail(problem);
	}
	return out;
}

function encoding(
	own: Exclude<MediaProfileInput, unknown[]>,
	defaults: NonNullable<MediaConfig["conversions"]>,
): Pick<MediaProfile, "format" | "quality" | "fit"> {
	return {
		format: own.format ?? defaults.format ?? "webp",
		quality: own.quality ?? defaults.quality ?? null,
		fit: own.fit ?? "contain",
	};
}

function qualityProblem(quality: number | null): string | null {
	const valid = quality === null || (Number.isInteger(quality) && quality >= 1 && quality <= 100);
	return valid
		? null
		: `conversion quality '${String(quality)}' must be a whole number from 1 to 100.`;
}

function encodingProblem({ format, fit, height, quality }: MediaProfile): string | null {
	if (!FORMATS.includes(format)) {
		return `unknown conversion format '${format}'.`;
	}
	if (fit !== "contain" && fit !== "cover") {
		return `unknown conversion fit '${String(fit)}': use 'contain' or 'cover'.`;
	}
	return fit === "cover" && height === null
		? "a 'cover' conversion profile needs a height."
		: qualityProblem(quality);
}
