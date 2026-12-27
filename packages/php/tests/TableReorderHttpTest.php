<?php

use Illuminate\Support\Facades\Schema;
use Tbtop\Admin\Tests\Fixtures\EcPost;
use Tbtop\Admin\Tests\Fixtures\ReorderPostsPage;
use Tbtop\Admin\Tests\ReorderHttpTestCase;

uses(ReorderHttpTestCase::class);

beforeEach(function (): void {
    ReorderPostsPage::$calls = [];
    Schema::create('ecposts', function ($table): void {
        $table->id();
        $table->string('title');
        $table->boolean('published')->default(false);
        $table->string('note')->default('');
        $table->string('status')->default('draft');
        $table->unsignedInteger('sort_order')->default(0);
    });
    // Seed in a known starting order: a=0, b=1, c=2.
    EcPost::create(['title' => 'a', 'published' => true, 'sort_order' => 0]);
    EcPost::create(['title' => 'b', 'published' => true, 'sort_order' => 1]);
    EcPost::create(['title' => 'c', 'published' => false, 'sort_order' => 2]);
});

function reorderIdsByTitle(array $titles): array
{
    return array_map(fn (string $t) => EcPost::where('title', $t)->value('id'), $titles);
}

// ---------------------------------------------------------------------------
// Happy path — sort_order rewritten to index order, refreshTable effect
// ---------------------------------------------------------------------------

it('Reorder: happy path writes sort_order to index order and returns refreshTable', function (): void {
    $ids = reorderIdsByTitle(['c', 'a', 'b']);

    $response = $this->postJson('/admin/reorder-posts/tables/ecposts/reorder', ['ids' => $ids]);

    $response->assertOk();
    expect($response->json('effects'))->toContain(['kind' => 'refreshTable', 'table' => 'ecposts']);
    expect(EcPost::where('title', 'c')->value('sort_order'))->toBe(0);
    expect(EcPost::where('title', 'a')->value('sort_order'))->toBe(1);
    expect(EcPost::where('title', 'b')->value('sort_order'))->toBe(2);
});

it('Reorder: a page offset writes positions after the previous pages', function (): void {
    // Page 2 of a one-row-per-page table: its rows sit after page 1's.
    $ids = reorderIdsByTitle(['b', 'a']);

    $this->postJson('/admin/reorder-posts/tables/ecposts/reorder', ['ids' => $ids, 'offset' => 10])
        ->assertOk();

    expect(EcPost::where('title', 'b')->value('sort_order'))->toBe(10);
    expect(EcPost::where('title', 'a')->value('sort_order'))->toBe(11);
});

it('Reorder: a negative or non-integer offset is a 422', function (mixed $offset): void {
    $ids = reorderIdsByTitle(['a', 'b', 'c']);

    $this->postJson('/admin/reorder-posts/tables/ecposts/reorder', ['ids' => $ids, 'offset' => $offset])
        ->assertStatus(422);
})->with([-1, 'x', 1.5]);

// ---------------------------------------------------------------------------
// Unknown table → 404
// ---------------------------------------------------------------------------

it('Reorder: unknown table returns 404', function (): void {
    $this->postJson('/admin/reorder-posts/tables/no_such_table/reorder', ['ids' => [1, 2, 3]])
        ->assertNotFound();
});

// ---------------------------------------------------------------------------
// Non-reorderable table → 422
// ---------------------------------------------------------------------------

it('Reorder: non-reorderable table returns 422', function (): void {
    $ids = reorderIdsByTitle(['a', 'b', 'c']);

    $this->postJson('/admin/reorder-posts/tables/ecposts_plain/reorder', ['ids' => $ids])
        ->assertStatus(422);
});

// ---------------------------------------------------------------------------
// Id outside query scope → rejected (security), nothing persisted
// ---------------------------------------------------------------------------

it('Reorder: id outside the scoped query is rejected and persists nothing', function (): void {
    // 'c' is unpublished; the scoped table only exposes published rows.
    $ids = reorderIdsByTitle(['a', 'b', 'c']);
    $original = EcPost::pluck('sort_order', 'title')->all();

    $this->postJson('/admin/reorder-posts/tables/ecposts_published/reorder', ['ids' => $ids])
        ->assertStatus(422);

    expect(EcPost::pluck('sort_order', 'title')->all())->toBe($original);
});

// ---------------------------------------------------------------------------
// Empty / invalid ids → 422
// ---------------------------------------------------------------------------

it('Reorder: empty ids array fails validation with 422', function (): void {
    $this->postJson('/admin/reorder-posts/tables/ecposts/reorder', ['ids' => []])
        ->assertStatus(422)
        ->assertJsonValidationErrors(['ids']);
});

it('Reorder: missing ids key fails validation with 422', function (): void {
    $this->postJson('/admin/reorder-posts/tables/ecposts/reorder', [])
        ->assertStatus(422)
        ->assertJsonValidationErrors(['ids']);
});

it('Reorder: a nested array id fails validation with 422 and persists nothing', function (): void {
    $ids = reorderIdsByTitle(['a', 'b']);
    $original = EcPost::pluck('sort_order', 'title')->all();

    $this->postJson('/admin/reorder-posts/tables/ecposts/reorder', ['ids' => [[$ids[0]], $ids[1]]])
        ->assertStatus(422)
        ->assertJsonValidationErrors(['ids.0']);

    expect(EcPost::pluck('sort_order', 'title')->all())->toBe($original);
});

it('Reorder: duplicate ids fail validation as duplicates, not as out of scope', function (): void {
    $ids = reorderIdsByTitle(['a', 'a', 'b']);
    $original = EcPost::pluck('sort_order', 'title')->all();

    $this->postJson('/admin/reorder-posts/tables/ecposts/reorder', ['ids' => $ids])
        ->assertStatus(422)
        ->assertJsonValidationErrors(['ids.1']);

    expect(EcPost::pluck('sort_order', 'title')->all())->toBe($original);
});

// ---------------------------------------------------------------------------
// reorderable($column, $using) — the closure replaces the package write
// ---------------------------------------------------------------------------

it('Reorder: a $using closure receives the ids in order and the package writes nothing', function (): void {
    $ids = reorderIdsByTitle(['c', 'a', 'b']);
    $original = EcPost::pluck('sort_order', 'title')->all();

    $response = $this->postJson('/admin/reorder-posts/tables/ecposts_custom/reorder', ['ids' => $ids]);

    $response->assertOk();
    expect(ReorderPostsPage::$calls)->toBe([['ids' => $ids, 'scoped' => 3]]);
    expect(EcPost::pluck('sort_order', 'title')->all())->toBe($original);
    expect($response->json('effects.0.kind'))->toBe('notify');
    expect($response->json('effects'))->not->toContain(['kind' => 'refreshTable', 'table' => 'ecposts_custom']);
});

it('Reorder: a $using closure that returns nothing gets the default refreshTable', function (): void {
    $ids = reorderIdsByTitle(['b', 'a']);

    $response = $this->postJson('/admin/reorder-posts/tables/ecposts_custom_published/reorder', ['ids' => $ids]);

    $response->assertOk();
    expect($response->json('effects'))->toContain(['kind' => 'refreshTable', 'table' => 'ecposts_custom_published']);
    expect(ReorderPostsPage::$calls)->toBe([['ids' => $ids, 'scoped' => 2]]);
});

it('Reorder: ids outside the scope never reach a $using closure', function (): void {
    $ids = reorderIdsByTitle(['a', 'b', 'c']);

    $this->postJson('/admin/reorder-posts/tables/ecposts_custom_published/reorder', ['ids' => $ids])
        ->assertStatus(422);

    expect(ReorderPostsPage::$calls)->toBe([]);
});
