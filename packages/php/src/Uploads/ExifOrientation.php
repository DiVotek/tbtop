<?php

namespace Tbtop\Admin\Uploads;

/**
 * A JPEG's EXIF orientation (tag 0x0112), read without ext-exif, and the GD
 * transform that turns the pixels upright. Phones store a portrait photo as
 * landscape pixels plus this tag; browsers honour it, GD does not, so a
 * variant or conversion made from the raw pixels would come out on its side.
 */
final class ExifOrientation
{
    /** 1 (upright) unless the blob is a JPEG whose EXIF says otherwise. */
    public static function read(string $blob): int
    {
        if (! str_starts_with($blob, "\xFF\xD8")) {
            return 1;
        }
        $at = 2;
        $len = strlen($blob);
        while ($at + 4 <= $len && $blob[$at] === "\xFF") {
            $marker = ord($blob[$at + 1]);
            $size = (ord($blob[$at + 2]) << 8) | ord($blob[$at + 3]);
            if ($marker === 0xDA || $size < 2) {
                return 1;
            }
            if ($marker === 0xE1 && $size >= 8 && substr($blob, $at + 4, 6) === "Exif\0\0") {
                return self::fromTiff(substr($blob, $at + 10, $size - 8));
            }
            $at += 2 + $size;
        }

        return 1;
    }

    /** True when the orientation swaps width and height (5–8). */
    public static function swapsSides(int $orientation): bool
    {
        return $orientation >= 5 && $orientation <= 8;
    }

    /** The image turned upright; the same image for orientation 1 or an unknown value. */
    public static function apply(\GdImage $img, int $orientation): \GdImage
    {
        // imagerotate() turns counter-clockwise.
        $rotate = match ($orientation) {
            3 => 180,
            5, 6 => 270,
            7, 8 => 90,
            default => 0,
        };
        if ($rotate !== 0) {
            $turned = imagerotate($img, $rotate, 0);
            $img = $turned === false ? $img : $turned;
        }
        $flip = match ($orientation) {
            2, 5, 7 => IMG_FLIP_HORIZONTAL,
            4 => IMG_FLIP_VERTICAL,
            default => null,
        };
        if ($flip !== null) {
            imageflip($img, $flip);
        }

        return $img;
    }

    private static function fromTiff(string $tiff): int
    {
        $order = substr($tiff, 0, 2);
        if ($order !== 'II' && $order !== 'MM') {
            return 1;
        }
        $u16 = static fn (int $at): int => (int) unpack($order === 'II' ? 'v' : 'n', $tiff, $at)[1];
        $u32 = static fn (int $at): int => (int) unpack($order === 'II' ? 'V' : 'N', $tiff, $at)[1];
        $len = strlen($tiff);
        $ifd = $len >= 8 ? $u32(4) : $len;
        if ($ifd + 2 > $len) {
            return 1;
        }
        $count = $u16($ifd);
        for ($i = 0; $i < $count && $ifd + 2 + ($i + 1) * 12 <= $len; $i++) {
            $entry = $ifd + 2 + $i * 12;
            if ($u16($entry) === 0x0112) {
                $value = $u16($entry + 8);

                return $value >= 1 && $value <= 8 ? $value : 1;
            }
        }

        return 1;
    }
}
