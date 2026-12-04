<?php

namespace App\Admin\Pages;

use App\Models\Post;
use Tbtop\Admin\Dsl\Column;
use Tbtop\Admin\Dsl\Node;
use Tbtop\Admin\Dsl\S;
use Tbtop\Admin\Pages\Page;

/**
 * Dedicated reorder demo. Kept separate from PostsIndexPage because that page
 * pins defaultSort('created_at','desc'), which would win over the reorder
 * column and break persisted order. No rowClick action here, but each row links
 * to its record: the drag starts only from the handle.
 */
class ReorderablePostsPage extends Page
{
    public static function path(): string
    {
        return 'reorderable-posts';
    }

    public static function nav(): ?array
    {
        return ['group' => 'Content', 'label' => 'Reorderable posts', 'order' => 2, 'icon' => 'list'];
    }

    public function title(): string
    {
        return 'Reorderable posts';
    }

    public function view(S $s): Node
    {
        return $s->stack([
            $s->table('posts')
                ->columns([
                    Column::make('id')
                        ->label('ID')
                        // A formatted key column: rows stay identified by `_key`.
                        ->formatUsing(fn ($value) => "#{$value}"),
                    Column::make('title')
                        ->label('Title')
                        ->kind('text')
                        ->translatable(),
                    Column::make('views')
                        ->label('Views')
                        ->number()
                        ->sortable()
                        ->align('right'),
                ])
                ->reorderable('sort_order')
                ->recordUrl(fn (Post $post) => PostEditPage::url(['post' => $post->id]))
                ->paginate(50, [25, 50, 100])
                ->query(fn () => Post::query())
                ->toNode(),
        ]);
    }
}
