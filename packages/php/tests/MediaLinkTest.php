<?php

use Illuminate\Http\UploadedFile;
use Illuminate\Support\Facades\Storage;
use Tbtop\Admin\Media\Models\Media;

beforeEach(function () {
    Storage::fake('public');
});

/** A row Go admin's LinkMedia writes: absolute URLs, no file on any disk. */
function linkedMedia(): Media
{
    return Media::create([
        'name' => 'sofa.jpg', 'disk' => Media::LINK_DISK, 'path' => 'https://cdn.example.com/photos/sofa.jpg',
        'mime' => 'image/jpeg', 'size' => 0, 'width' => 1500, 'height' => 1000,
        'sizes' => ['thumb' => ['path' => 'https://cdn.example.com/photos/sofa-thumb.webp', 'width' => 320, 'height' => 213, 'mime' => 'image/webp']],
    ]);
}

it('shows a linked item at the URLs it was linked with', function () {
    $media = linkedMedia();

    $this->getJson("/admin/api/media/{$media->id}")->assertOk()
        ->assertJsonPath('url', 'https://cdn.example.com/photos/sofa.jpg')
        ->assertJsonPath('sizes.thumb.url', 'https://cdn.example.com/photos/sofa-thumb.webp');
});

it('shows no URL for a linked item whose URL is not http(s)', function () {
    $media = linkedMedia();
    $media->update(['path' => 'javascript:alert(1)', 'sizes' => ['thumb' => ['path' => 'data:image/png;base64,AA', 'width' => 1, 'height' => 1, 'mime' => 'image/png']]]);

    $this->getJson("/admin/api/media/{$media->id}")->assertOk()
        ->assertJsonPath('url', '')
        ->assertJsonPath('sizes.thumb.url', '');
});

it('redirects the download of a linked item to its URL', function () {
    $media = linkedMedia();

    $this->get("/admin/api/media/{$media->id}/download")->assertRedirect('https://cdn.example.com/photos/sofa.jpg');
});

it('does not follow a linked item whose URL is not http(s)', function () {
    $media = linkedMedia();
    $media->update(['path' => 'javascript:alert(1)']);

    $this->get("/admin/api/media/{$media->id}/download")->assertNotFound();
});

it('deletes only the row of a linked item', function () {
    $media = linkedMedia();

    $this->deleteJson("/admin/api/media/{$media->id}")->assertNoContent();

    expect(Media::query()->count())->toBe(0);
});

it('skips a linked item when regenerating variants', function () {
    $media = linkedMedia();

    $this->artisan('tbtop:media-regenerate', ['--force' => true])->assertSuccessful();

    expect($media->refresh()->sizes)->toHaveKeys(['thumb'])->toHaveCount(1)
        ->and(Storage::disk('public')->allFiles())->toBe([]);
});

it('replacing a linked item stores the panel its own file', function () {
    $media = linkedMedia();

    $data = $this->post("/admin/api/media/{$media->id}/replace", ['file' => UploadedFile::fake()->image('own.png', 40, 30)])
        ->assertOk()->json();

    expect($media->refresh()->disk)->toBe('public')
        ->and($data['url'])->not->toStartWith('https://cdn.example.com')
        ->and(Storage::disk('public')->exists($media->path))->toBeTrue();
});
