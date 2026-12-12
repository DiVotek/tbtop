<?php

use Illuminate\Http\UploadedFile;
use Illuminate\Support\Facades\Storage;
use Tbtop\Admin\Media\MediaRegenerator;
use Tbtop\Admin\Media\Models\Media;
use Tbtop\Admin\Uploads\ConversionProfile;
use Tbtop\Admin\Uploads\ExifOrientation;

beforeEach(function () {
    Storage::fake('public');
});

/** A GD image painted column by column: $paint(x, y) returns [r, g, b]. */
function paintedImage(int $width, int $height, Closure $paint): GdImage
{
    $img = imagecreatetruecolor($width, $height);
    for ($x = 0; $x < $width; $x++) {
        for ($y = 0; $y < $height; $y++) {
            [$r, $g, $b] = $paint($x, $y);
            imagesetpixel($img, $x, $y, (int) imagecolorallocate($img, $r, $g, $b));
        }
    }

    return $img;
}

/** A JPEG with an EXIF APP1 segment carrying just the orientation tag. */
function jpegWithOrientation(GdImage $img, int $orientation, bool $bigEndian = false): string
{
    ob_start();
    imagejpeg($img, null, 95);
    $jpeg = (string) ob_get_clean();
    $u16 = fn (int $v) => pack($bigEndian ? 'n' : 'v', $v);
    $u32 = fn (int $v) => pack($bigEndian ? 'N' : 'V', $v);
    $tiff = ($bigEndian ? 'MM' : 'II').$u16(42).$u32(8)
        .$u16(1).$u16(0x0112).$u16(3).$u32(1).$u16($orientation).$u16(0)
        .$u32(0);
    $app1 = "Exif\0\0".$tiff;

    return "\xFF\xD8\xFF\xE1".pack('n', strlen($app1) + 2).$app1.substr($jpeg, 2);
}

/** [r, g, b] of a stored variant's pixel. */
function variantPixel(string $path, int $x, int $y): array
{
    $img = imagecreatefromstring((string) Storage::disk('public')->get($path));
    $c = imagecolorsforindex($img, imagecolorat($img, $x, $y));

    return [$c['red'], $c['green'], $c['blue']];
}

it('reads the fit of a long-form profile and refuses a bad one', function () {
    $profiles = ConversionProfile::fromConfig(['profiles' => [
        'card' => ['width' => 400, 'height' => 300, 'fit' => 'cover'],
        'thumb' => [320, 320],
    ]]);

    expect($profiles['card']->isCover())->toBeTrue()
        ->and($profiles['thumb']->isCover())->toBeFalse()
        ->and(fn () => ConversionProfile::fromConfig(['profiles' => ['x' => ['width' => 10, 'height' => 10, 'fit' => 'fill']]]))
        ->toThrow(InvalidArgumentException::class, "Media profile 'x': Unknown conversion fit 'fill'")
        ->and(fn () => ConversionProfile::fromConfig(['profiles' => ['x' => ['width' => 10, 'fit' => 'cover']]]))
        ->toThrow(InvalidArgumentException::class, "Media profile 'x': A 'cover' conversion profile needs a height.")
        ->and(fn () => ConversionProfile::fromConfig(['profiles' => ['x' => ['width' => 10, 'height' => 10, 'fit' => true]]]))
        ->toThrow(InvalidArgumentException::class, "Media profile 'x': the fit must be 'contain' or 'cover'.");
});

it('a cover profile crops around the centre to fill its box', function () {
    config()->set('tbtop-admin.media.profiles', ['square' => ['width' => 40, 'height' => 40, 'fit' => 'cover', 'format' => 'png']]);
    // 120×60: red left quarter, green middle half, blue right quarter.
    $img = paintedImage(120, 60, fn (int $x) => $x < 30 ? [255, 0, 0] : ($x >= 90 ? [0, 0, 255] : [0, 255, 0]));
    ob_start();
    imagepng($img);
    $file = UploadedFile::fake()->createWithContent('stripes.png', (string) ob_get_clean());

    $data = $this->postJson('/admin/api/media/upload', ['file' => $file])->assertStatus(201)->json();

    expect($data['sizes']['square'])->toMatchArray(['width' => 40, 'height' => 40]);
    $path = Media::firstOrFail()->sizes['square']['path'];
    foreach ([[0, 0], [39, 0], [0, 39], [39, 39], [20, 20]] as [$x, $y]) {
        expect(variantPixel($path, $x, $y))->toBe([0, 255, 0]);
    }
});

it('a cover profile crops an image smaller than its box to the ratio, not up', function () {
    config()->set('tbtop-admin.media.profiles', ['square' => ['width' => 400, 'height' => 400, 'fit' => 'cover', 'format' => 'png']]);
    $file = UploadedFile::fake()->image('small.png', 300, 150);

    $data = $this->postJson('/admin/api/media/upload', ['file' => $file])->assertStatus(201)->json();

    expect($data['sizes']['square'])->toMatchArray(['width' => 150, 'height' => 150]);
});

it('reads the EXIF orientation of a JPEG in either byte order and ignores the rest', function () {
    $img = paintedImage(4, 2, fn () => [0, 0, 0]);

    expect(ExifOrientation::read(jpegWithOrientation($img, 6)))->toBe(6)
        ->and(ExifOrientation::read(jpegWithOrientation($img, 3, bigEndian: true)))->toBe(3)
        ->and(ExifOrientation::read(jpegWithOrientation($img, 42)))->toBe(1)
        ->and(ExifOrientation::read("\x89PNG\r\n\x1a\n"))->toBe(1)
        ->and(ExifOrientation::read("\xFF\xD8\xFF\xE1\x00"))->toBe(1)
        ->and(ExifOrientation::read("\xFF\xD8\xFF\xE1\x00\x04Exif\0\0II*\0"))->toBe(1);
});

it('turns a phone photo upright by its EXIF orientation before sizing and variants', function () {
    config()->set('tbtop-admin.media.profiles', ['thumb' => ['width' => 100, 'height' => 100, 'format' => 'png']]);
    // Stored sideways (orientation 6: turn 90° clockwise): left half red, right half blue.
    $img = paintedImage(40, 20, fn (int $x) => $x < 20 ? [255, 0, 0] : [0, 0, 255]);
    $file = UploadedFile::fake()->createWithContent('phone.jpg', jpegWithOrientation($img, 6));

    $data = $this->postJson('/admin/api/media/upload', ['file' => $file])->assertStatus(201)->json();

    expect($data)->toMatchArray(['width' => 20, 'height' => 40])
        ->and($data['sizes']['thumb'])->toMatchArray(['width' => 20, 'height' => 40]);
    $path = Media::firstOrFail()->sizes['thumb']['path'];
    [$r, , $b] = variantPixel($path, 10, 5);
    expect($r)->toBeGreaterThan(200)->and($b)->toBeLessThan(60);
    [$r, , $b] = variantPixel($path, 10, 34);
    expect($b)->toBeGreaterThan(200)->and($r)->toBeLessThan(60);
});

it('applies each EXIF orientation as the matching turn and mirror', function (int $orientation, array $topLeft) {
    // Upright, the image is 2×3 with distinct corners; each orientation stores
    // it transformed, and decoding must bring the red corner back to the top left.
    $upright = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0]];
    $stored = paintedImage(...$topLeft);
    $out = ExifOrientation::apply($stored, $orientation);
    $c = imagecolorsforindex($out, imagecolorat($out, 0, 0));

    expect([imagesx($out), imagesy($out)])->toBe([2, 3])
        ->and([$c['red'], $c['green'], $c['blue']])->toBe($upright[0]);
})->with(function () {
    // Stored dimensions and where the upright top-left (red) pixel sits in the stored image.
    $cases = [1 => [2, 3, 0, 0], 2 => [2, 3, 1, 0], 3 => [2, 3, 1, 2], 4 => [2, 3, 0, 2],
        5 => [3, 2, 0, 0], 6 => [3, 2, 0, 1], 7 => [3, 2, 2, 1], 8 => [3, 2, 2, 0]];
    foreach ($cases as $o => [$w, $h, $rx, $ry]) {
        yield "orientation {$o}" => [$o, [$w, $h, fn (int $x, int $y) => $x === $rx && $y === $ry ? [255, 0, 0] : [0, 0, 0]]];
    }
});

it('regenerating a phone photo stored before orientation turns its size upright', function () {
    $img = paintedImage(40, 20, fn () => [255, 0, 0]);
    Storage::disk('public')->put('tbtop-media/phone.jpg', jpegWithOrientation($img, 6));
    $media = Media::create([
        'name' => 'phone.jpg', 'disk' => 'public', 'path' => 'tbtop-media/phone.jpg', 'mime' => 'image/jpeg',
        'size' => 1, 'width' => 40, 'height' => 20, 'sizes' => [],
    ]);

    MediaRegenerator::regenerate($media, ConversionProfile::fromConfig(['profiles' => ['thumb' => ['width' => 100, 'height' => 100, 'format' => 'png']]]), force: true);

    expect($media->fresh()->only('width', 'height'))->toBe(['width' => 20, 'height' => 40])
        ->and($media->fresh()->sizes['thumb'])->toMatchArray(['width' => 20, 'height' => 40]);
});
