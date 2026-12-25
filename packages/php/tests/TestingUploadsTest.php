<?php

use Illuminate\Support\Facades\Storage;
use Tbtop\Admin\Tests\Fixtures\TestingUploadsPage;
use Tbtop\Admin\Tests\TestingApiTestCase;

uses(TestingApiTestCase::class);

// The page hands a stored upload over as {path, url}; the client posts back
// only the path, and the tester submits the prefilled record the same way.
it('resubmits stored uploads as their paths', function (): void {
    TestingUploadsPage::$submitted = null;

    tbtop(TestingUploadsPage::class)->form('settings')->fill(['name' => 'Shop 2'])->submit()
        ->assertHasNoErrors()
        ->assertNotified('Saved');

    expect(TestingUploadsPage::$submitted)->toMatchArray([
        'logo' => 'logos/a.png',
        'gallery' => ['g/1.png', 'g/2.png'],
        'icon' => 'icons/i.png',
    ]);
});

// Without a URL the field shows the file's name beside an empty grey thumbnail.
it('ships stored uploads with their URLs in repeater rows and modal forms', function (): void {
    $stored = fn (string $path): array => ['path' => $path, 'url' => Storage::disk('public')->url($path)];

    $page = tbtop(TestingUploadsPage::class)
        ->assertFieldValue('logo', $stored('logos/a.png'))
        ->assertFieldValue('slides', [['title' => 'One', 'image' => $stored('slides/one.png')]]);
    $page->openAction('editLogo', ['id' => 1])->assertFormData(['logo' => $stored('logos/modal.png')]);
});
