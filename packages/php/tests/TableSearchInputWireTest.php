<?php

use Tbtop\Admin\Dsl\Column;
use Tbtop\Admin\Dsl\S;

function encodeSearchInput(mixed $value): array
{
    return json_decode(json_encode($value), true);
}

it('ships a column-level searchable() in options.searchable, so the client shows the search input', function (): void {
    $table = (new S)->table('posts')
        ->columns([Column::make('title')->searchable(), Column::make('status')])
        ->query(fn () => null);

    expect(encodeSearchInput($table->toNode())['options']['searchable'])->toBe(['title']);
});

it('unions the table-level list with searchable columns', function (): void {
    $table = (new S)->table('posts')
        ->columns([Column::make('title'), Column::make('slug')->searchable()])
        ->searchable(['title'])
        ->query(fn () => null);

    expect(encodeSearchInput($table->toNode())['options']['searchable'])->toBe(['title', 'slug']);
});

it('leaves options.searchable out when nothing is searchable', function (): void {
    $table = (new S)->table('posts')
        ->columns([Column::make('title')])
        ->query(fn () => null);

    expect(encodeSearchInput($table->toNode())['options'])->not->toHaveKey('searchable');
});
