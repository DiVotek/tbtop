<?php

use Illuminate\Support\Facades\Schema;
use Illuminate\Testing\TestResponse;
use Tbtop\Admin\Tests\Fixtures\SdPost;
use Tbtop\Admin\Tests\SoftDeletesHttpTestCase;

uses(SoftDeletesHttpTestCase::class);

// Restore and force delete act only on trashed rows of the table holding
// them, read through its query: a key from the request is never enough.

beforeEach(function (): void {
    Schema::create('sdposts', function ($table): void {
        $table->id();
        $table->string('title');
        $table->boolean('published')->default(false);
        $table->softDeletes();
    });
    $this->mine = SdPost::create(['title' => 'Mine', 'published' => true]);
    $this->mine->delete();
    $this->theirs = SdPost::create(['title' => 'Theirs', 'published' => false]);
    $this->theirs->delete();
    $this->live = SdPost::create(['title' => 'Live', 'published' => true]);
});

function scopedAction(string $name, array $payload): TestResponse
{
    return test()->postJson("/admin/scoped-soft-deletes/actions/{$name}", ['payload' => $payload]);
}

it('restores a trashed row outside the table scope as a 404', function (): void {
    scopedAction('restore', ['row' => ['id' => $this->theirs->id]])->assertNotFound();

    expect(SdPost::onlyTrashed()->find($this->theirs->id))->not->toBeNull();
});

it('force-deletes a trashed row outside the table scope as a 404', function (): void {
    scopedAction('forceDelete', ['row' => ['id' => $this->theirs->id]])->assertNotFound();

    expect(SdPost::withTrashed()->find($this->theirs->id))->not->toBeNull();
});

it('never force-deletes a live row', function (): void {
    scopedAction('forceDelete', ['row' => ['id' => $this->live->id]])->assertNotFound();
    scopedAction('forceDeleteSelected', ['selection' => [$this->live->id], 'bulk' => ['table' => 'published']])->assertOk();

    expect(SdPost::find($this->live->id))->not->toBeNull();
});

it('restores only the in-scope rows of a mixed selection', function (): void {
    scopedAction('restoreSelected', [
        'selection' => [$this->mine->id, $this->theirs->id], 'bulk' => ['table' => 'published'],
    ])->assertOk();

    expect(SdPost::find($this->mine->id))->not->toBeNull()
        ->and(SdPost::onlyTrashed()->find($this->theirs->id))->not->toBeNull();
});

it('force-deletes only the in-scope trashed rows of a mixed selection', function (): void {
    scopedAction('forceDeleteSelected', [
        'selection' => [$this->mine->id, $this->theirs->id, $this->live->id], 'bulk' => ['table' => 'published'],
    ])->assertOk();

    expect(SdPost::withTrashed()->find($this->mine->id))->toBeNull()
        ->and(SdPost::withTrashed()->find($this->theirs->id))->not->toBeNull()
        ->and(SdPost::find($this->live->id))->not->toBeNull();
});

it('keeps the scope when the client leaves out the bulk table', function (): void {
    scopedAction('forceDeleteSelected', ['selection' => [$this->theirs->id]])->assertOk();

    expect(SdPost::withTrashed()->find($this->theirs->id))->not->toBeNull();
});

it('restores an in-scope trashed row by row', function (): void {
    scopedAction('restore', ['row' => ['id' => $this->mine->id]])->assertOk();

    expect(SdPost::find($this->mine->id))->not->toBeNull();
});

it('answers 404 for a restore action that belongs to no table rows', function (): void {
    scopedAction('restoreFromHeader', ['row' => ['id' => $this->mine->id]])->assertNotFound();

    expect(SdPost::onlyTrashed()->find($this->mine->id))->not->toBeNull();
});

// On a record's own page the action acts on the page's record, never on an id
// from the request, and only while that record is in the trash.

it('restores the page record and ignores an id in the payload', function (): void {
    $this->postJson("/admin/sdposts/{$this->mine->id}/actions/restore", ['payload' => ['row' => ['id' => $this->theirs->id]]])
        ->assertOk();

    expect(SdPost::find($this->mine->id))->not->toBeNull()
        ->and(SdPost::onlyTrashed()->find($this->theirs->id))->not->toBeNull();
});

it('force-deletes the page record while it is trashed', function (): void {
    $this->postJson("/admin/sdposts/{$this->mine->id}/actions/forceDelete", ['payload' => []])->assertOk();

    expect(SdPost::withTrashed()->find($this->mine->id))->toBeNull();
});

it('answers 404 for a record page action on a live record', function (): void {
    $this->postJson("/admin/sdposts/{$this->live->id}/actions/forceDelete", ['payload' => []])->assertNotFound();
    $this->postJson("/admin/sdposts/{$this->live->id}/actions/restore", ['payload' => []])->assertNotFound();

    expect(SdPost::find($this->live->id))->not->toBeNull();
});
