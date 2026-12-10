<?php

namespace Tbtop\Admin\Uploads;

use InvalidArgumentException;

/**
 * One `media.profiles` entry. Accepts the short `[maxW, maxH]` form or the
 * long `['width' => .., 'height' => .., 'format' => .., 'quality' => .., 'fit' => ..]` form;
 * format/quality fall back to `media.conversions`. Leaving the height out
 * (`[maxW]`, or no `height` key) makes a width-only responsive profile: it
 * bounds the width alone and is skipped for an image no wider than that.
 * `'fit' => 'cover'` (long form) fills `width×height` exactly: the image is
 * cropped around its centre to the box's ratio, then scaled down to the box
 * (never up). The default, `'contain'`, fits the image inside the box.
 */
final readonly class ConversionProfile
{
    public function __construct(
        public int $maxWidth,
        public ?int $maxHeight,
        public string $format,
        public ?int $quality,
        public string $fit = self::CONTAIN,
    ) {
        if (! ImageEncoder::isKnownFormat($format)) {
            throw new InvalidArgumentException("Unknown conversion format '{$format}'.");
        }
        if ($fit !== self::CONTAIN && $fit !== self::COVER) {
            throw new InvalidArgumentException("Unknown conversion fit '{$fit}': use 'contain' or 'cover'.");
        }
        if ($fit === self::COVER && $maxHeight === null) {
            throw new InvalidArgumentException("A 'cover' conversion profile needs a height.");
        }
    }

    /** Fits the image inside the box, keeping its ratio. */
    public const string CONTAIN = 'contain';

    /** Fills the box exactly, cropping the overflow around the centre. */
    public const string COVER = 'cover';

    public function isCover(): bool
    {
        return $this->fit === self::COVER;
    }

    /** True for a width-only profile, the kind a srcset is built from. */
    public function isResponsive(): bool
    {
        return $this->maxHeight === null;
    }

    /**
     * @param  array<string, mixed>  $mediaConfig  the `tbtop-admin.media` block
     * @return array<string, self>
     */
    public static function fromConfig(array $mediaConfig): array
    {
        $defaults = (array) ($mediaConfig['conversions'] ?? []);
        $defaultFormat = (string) ($defaults['format'] ?? 'webp');
        $defaultQuality = isset($defaults['quality']) ? (int) $defaults['quality'] : null;

        $out = [];
        foreach ((array) ($mediaConfig['profiles'] ?? []) as $name => $entry) {
            $out[(string) $name] = self::fromEntry((string) $name, $entry, $defaultFormat, $defaultQuality);
        }

        return $out;
    }

    private static function fromEntry(string $name, mixed $entry, string $defaultFormat, ?int $defaultQuality): self
    {
        if (! is_array($entry)) {
            throw new InvalidArgumentException("Media profile '{$name}' must be an array.");
        }
        $isShort = array_is_list($entry);
        $width = $isShort ? ($entry[0] ?? null) : ($entry['width'] ?? null);
        $height = $isShort ? ($entry[1] ?? null) : ($entry['height'] ?? null);
        if (! is_int($width) || $width < 1 || ($height !== null && (! is_int($height) || $height < 1))) {
            throw new InvalidArgumentException("Media profile '{$name}' needs a positive integer width and, if set, height.");
        }
        $format = $isShort ? null : ($entry['format'] ?? null);
        $quality = $isShort ? null : ($entry['quality'] ?? null);
        $fit = $isShort ? null : ($entry['fit'] ?? null);
        if ($fit !== null && ! is_string($fit)) {
            throw new InvalidArgumentException("Media profile '{$name}': the fit must be 'contain' or 'cover'.");
        }

        try {
            return new self(
                $width,
                $height,
                is_string($format) ? $format : $defaultFormat,
                is_int($quality) ? $quality : $defaultQuality,
                is_string($fit) ? $fit : self::CONTAIN,
            );
        } catch (InvalidArgumentException $e) {
            throw new InvalidArgumentException("Media profile '{$name}': {$e->getMessage()}", 0, $e);
        }
    }
}
