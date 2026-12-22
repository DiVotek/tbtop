<?php

use Tbtop\Admin\Actions\ActionCtx;
use Tbtop\Admin\Dsl\Actions\DeleteAction;
use Tbtop\Admin\Dsl\Actions\ExportAction;
use Tbtop\Admin\Dsl\S;

function twoTablesWithDelete(S $s, string $second = 'delete'): void
{
    $s->table('posts')->rowActions([DeleteAction::make($s, fn (ActionCtx $ctx) => null)]);
    $s->table('pages')->rowActions([DeleteAction::make($s, fn (ActionCtx $ctx) => null, $second)]);
}

it('fails the build when two tables carry a same-named DeleteAction', function () {
    $s = new S;
    twoTablesWithDelete($s);

    expect(fn () => $s->assertUniqueNames())
        ->toThrow(LogicException::class, 'Duplicate action name "delete" on one page');
});

it('resolves each distinctly named action to its own handler', function () {
    $s = new S;
    twoTablesWithDelete($s, 'delete-page');
    $s->assertUniqueNames();

    expect($s->reachableAction('delete'))->not->toBe($s->reachableAction('delete-page'))
        ->and($s->reachableAction('delete-page')?->name)->toBe('delete-page');
});

it('fails the build on a duplicate form, table, chart or stat name', function (Closure $register, string $kind) {
    $s = new S;
    $register($s);
    $register($s);

    expect(fn () => $s->assertUniqueNames())
        ->toThrow(LogicException::class, "Duplicate {$kind} name");
})->with([
    'form' => [fn (S $s) => $s->form('edit', []), 'form'],
    'table' => [fn (S $s) => $s->table('posts'), 'table'],
    'chart' => [fn (S $s) => $s->chart('views', 'bar'), 'chart'],
    'stat' => [fn (S $s) => $s->stat('Posts'), 'stat'],
]);

it('lets client-only actions repeat', function () {
    $s = new S;
    $s->action('cancel')->url('/admin/posts');
    $s->action('cancel')->url('/admin/posts');
    $s->action('save')->submit();
    $s->action('save')->submit();

    ExportAction::make($s);
    ExportAction::make($s, filename: 'selected');

    $s->assertUniqueNames();
    expect($s->reachableAction('save'))->not->toBeNull();
});

it('a when(false) registration neither clashes nor shadows the included one', function () {
    $s = new S;
    $included = $s->table('posts');
    $s->table('posts')->when(false);

    $s->assertUniqueNames();
    expect($s->reachableTable('posts'))->toBe($included)
        ->and($s->collectedTables()['posts'])->toBe($included);

    $later = new S;
    $later->table('posts')->when(false);
    $second = $later->table('posts');
    expect($later->reachableTable('posts'))->toBe($second);
});

it('two server actions under one name clash even when only one carries a handler', function () {
    $s = new S;
    $s->action('publish')->handle(fn () => null);
    $s->action('publish')->url('/x');
    $s->action('publish')->handle(fn () => null);

    expect(fn () => $s->assertUniqueNames())->toThrow(LogicException::class);
});
