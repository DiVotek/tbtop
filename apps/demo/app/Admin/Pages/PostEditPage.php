<?php

namespace App\Admin\Pages;

use App\Admin\Pages\Concerns\PostFormFields;
use App\Models\Post;
use Tbtop\Admin\Actions\ActionCtx;
use Tbtop\Admin\Actions\Effects;
use Tbtop\Admin\Dsl\Actions\FormActions;
use Tbtop\Admin\Dsl\Node;
use Tbtop\Admin\Dsl\S;
use Tbtop\Admin\Pages\Page;

class PostEditPage extends Page
{
    use PostFormFields;

    public static function path(): string
    {
        return 'posts/{post}/edit';
    }

    public function title(): string
    {
        return 'Edit post';
    }

    public function view(S $s): Node
    {
        $post = Post::findOrFail(request()->route('post'));

        return $s->stack([
            $s->form('post', [
                $s->row([
                    $s->unsavedIndicator(),
                    // Autosave runs this button's action in the background (see ->autosave below).
                    $s->action('saveDraft')->label('Save draft')
                        ->withoutValidation()
                        ->handle(function (ActionCtx $ctx): Effects {
                            $post = Post::findOrFail($ctx->request->route('post'));
                            $post->update(array_intersect_key($ctx->form, array_flip(['title', 'intro', 'body'])));

                            return Effects::make()->notify('Draft saved');
                        }, needs: ['form']),
                    $s->action('unpublish')->label('Unpublish')
                        ->withoutValidation()
                        ->handle(function (ActionCtx $ctx): Effects {
                            Post::query()->whereKey($ctx->request->route('post'))->update([
                                'published' => false,
                                'published_at' => null,
                            ]);

                            return Effects::make()->notify('Post unpublished')
                                ->setFormData(['published' => false, 'published_at' => null]);
                        }, needs: ['form']),
                ]),
                ...$this->postFormSections($s, "unique:posts,slug,{$post->id}"),
                FormActions::saveCancel($s, '/admin/posts', extra: [
                    $s->action('delete')->label('Delete')->color('danger')
                        ->confirm('Delete post?', 'This cannot be undone.')
                        ->handle(function (ActionCtx $ctx): Effects {
                            Post::whereKey($ctx->request->route('post'))->delete();

                            return Effects::make()->notify('Post deleted')->redirect('/admin/posts');
                        }),
                ]),
            ])
                ->record($post->toArray())
                // Drafts only: a published post is saved on purpose, with Save.
                ->autosave($post->published ? null : 'saveDraft', idle: 5, max: 30)
                ->onSubmit(function (ActionCtx $ctx): Effects {
                    Post::findOrFail($ctx->params['post'] ?? null)->update($ctx->form);

                    return Effects::make()->notify('Saved');
                }),
        ]);
    }
}
