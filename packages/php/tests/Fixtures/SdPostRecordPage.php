<?php

namespace Tbtop\Admin\Tests\Fixtures;

use Tbtop\Admin\Dsl\Actions\ForceDeleteAction;
use Tbtop\Admin\Dsl\Actions\RestoreAction;
use Tbtop\Admin\Dsl\Node;
use Tbtop\Admin\Dsl\S;
use Tbtop\Admin\Pages\Page;

/** A post's own page: restore and force delete act on the post it loaded, no table involved. */
class SdPostRecordPage extends Page
{
    public static function path(): string
    {
        return 'sdposts/{post}';
    }

    public function view(S $s): Node
    {
        $post = SdPost::withTrashed()->findOrFail(request()->route('post'));

        return $s->stack([
            $s->actionsRow([RestoreAction::forRecord($s, $post), ForceDeleteAction::forRecord($s, $post)]),
        ]);
    }
}
