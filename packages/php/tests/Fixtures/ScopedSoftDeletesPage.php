<?php

namespace Tbtop\Admin\Tests\Fixtures;

use Tbtop\Admin\Dsl\Actions\RestoreAction;
use Tbtop\Admin\Dsl\Node;
use Tbtop\Admin\Dsl\S;
use Tbtop\Admin\Pages\Page;

/**
 * ->softDeletes() over a scoped table: the table shows only published posts,
 * so restore and force delete must not reach the others. A standalone
 * RestoreAction in the header belongs to no table's rows.
 */
class ScopedSoftDeletesPage extends Page
{
    public static function path(): string
    {
        return 'scoped-soft-deletes';
    }

    public function view(S $s): Node
    {
        return $s->stack([
            $s->table('published')
                ->columns(['title' => 'Title'])
                ->query(fn () => SdPost::query()->where('published', true))
                ->headerActions([RestoreAction::make($s, SdPost::class, 'restoreFromHeader')])
                ->softDeletes($s, SdPost::class)
                ->toNode(),
        ]);
    }
}
