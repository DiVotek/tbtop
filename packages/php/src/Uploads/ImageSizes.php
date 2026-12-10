<?php

namespace Tbtop\Admin\Uploads;

use Illuminate\Http\UploadedFile;
use Illuminate\Support\Facades\Storage;
use Throwable;

/**
 * @phpstan-type Variant array{path: string, width: int, height: int, mime: string}
 */
final class ImageSizes
{
    /**
     * The image's displayed width and height: sides swapped for a JPEG whose
     * EXIF orientation turns it a quarter.
     *
     * @return array{0: int|null, 1: int|null}
     */
    public static function dimensions(UploadedFile $file): array
    {
        $path = (string) $file->getRealPath();
        $info = @getimagesize($path);
        if ($info === false) {
            return [null, null];
        }
        // The whole file, as fromBlob() decodes it: an EXIF block can sit past large ICC segments.
        $blob = (string) @file_get_contents($path);

        return ExifOrientation::swapsSides(ExifOrientation::read($blob)) ? [$info[1], $info[0]] : [$info[0], $info[1]];
    }

    /**
     * Generates resized variants (fit inside or cover, never upscaled) next to the
     * original, keyed by profile name. A responsive (width-only) profile is
     * skipped for an image no wider than it. Non-images and missing GD degrade
     * to no variants. A format
     * GD cannot encode falls back to png per variant. If a variant throws, the
     * variants already written are deleted before the exception propagates.
     *
     * @param  array<string, ConversionProfile>  $profiles
     * @return array<string, Variant>
     */
    public static function generate(UploadedFile $file, string $path, string $disk, array $profiles): array
    {
        if ($profiles === [] || ! function_exists('imagecreatefromstring')) {
            return [];
        }
        $source = ImageEncoder::fromUpload($file);

        return $source === null ? [] : self::fromImage($source, $path, $disk, $profiles);
    }

    /**
     * generate() for an already decoded image, such as a stored original being
     * regenerated. Same cleanup on failure.
     *
     * @param  array<string, ConversionProfile>  $profiles
     * @return array<string, Variant>
     */
    public static function fromImage(\GdImage $source, string $path, string $disk, array $profiles): array
    {
        $out = [];
        try {
            foreach ($profiles as $name => $profile) {
                $variant = self::variant($source, $path, $disk, (string) $name, $profile);
                if ($variant !== null) {
                    $out[(string) $name] = $variant;
                }
            }
        } catch (Throwable $e) {
            Storage::disk($disk)->delete(array_column($out, 'path'));

            throw $e;
        }

        return $out;
    }

    /** @return Variant|null */
    private static function variant(
        \GdImage $source,
        string $path,
        string $disk,
        string $name,
        ConversionProfile $profile,
    ): ?array {
        // A responsive variant no narrower than the original adds nothing to a srcset.
        if ($profile->isResponsive() && imagesx($source) <= $profile->maxWidth) {
            return null;
        }
        $resized = $profile->isCover() ? self::cover($source, $profile) : self::contain($source, $profile);
        if ($resized === false) {
            return null;
        }
        $newW = imagesx($resized);
        $newH = imagesy($resized);
        $enc = ImageEncoder::encode($resized, $profile->format, $profile->quality)
            ?? ImageEncoder::encode($resized, 'png');
        if ($enc === null) {
            return null;
        }

        $info = pathinfo($path);
        $variantPath = "{$info['dirname']}/{$info['filename']}-{$name}.{$enc['ext']}";
        Storage::disk($disk)->put($variantPath, $enc['blob']);

        return ['path' => $variantPath, 'width' => $newW, 'height' => $newH, 'mime' => $enc['mimeType']];
    }

    /** Scaled to fit inside the box, never up. */
    private static function contain(\GdImage $source, ConversionProfile $profile): \GdImage|false
    {
        $w = imagesx($source);
        $h = imagesy($source);
        $heightScale = $profile->maxHeight === null ? 1 : $profile->maxHeight / $h;
        $scale = min($profile->maxWidth / $w, $heightScale, 1);

        return imagescale($source, max((int) round($w * $scale), 1), max((int) round($h * $scale), 1));
    }

    /**
     * The largest centred region with the box's ratio, scaled down to the box
     * (never up): an image smaller than the box keeps that region's size.
     */
    private static function cover(\GdImage $source, ConversionProfile $profile): \GdImage|false
    {
        $w = imagesx($source);
        $h = imagesy($source);
        $boxW = $profile->maxWidth;
        $boxH = (int) $profile->maxHeight;
        [$cropW, $cropH] = [$w, intdiv($w * $boxH, $boxW)];
        if ($cropH > $h) {
            [$cropW, $cropH] = [intdiv($h * $boxW, $boxH), $h];
        }
        $cropW = max($cropW, 1);
        $cropH = max($cropH, 1);
        [$outW, $outH] = $cropW > $boxW ? [$boxW, $boxH] : [$cropW, min($boxH, $cropH)];
        $dst = imagecreatetruecolor($outW, $outH);
        if ($dst === false) {
            return false;
        }
        imagealphablending($dst, false);
        imagesavealpha($dst, true);
        $copied = imagecopyresampled($dst, $source, 0, 0, intdiv($w - $cropW, 2), intdiv($h - $cropH, 2), $outW, $outH, $cropW, $cropH);

        return $copied ? $dst : false;
    }
}
