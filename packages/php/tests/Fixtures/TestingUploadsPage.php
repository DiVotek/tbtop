<?php

namespace Tbtop\Admin\Tests\Fixtures;

use Tbtop\Admin\Actions\ActionCtx;
use Tbtop\Admin\Actions\Effects;
use Tbtop\Admin\Dsl\Node;
use Tbtop\Admin\Dsl\S;
use Tbtop\Admin\Pages\Page;

/** A form whose record already holds stored uploads, for the testing API's resubmit. */
class TestingUploadsPage extends Page
{
    /** @var array<string, mixed>|null */
    public static ?array $submitted = null;

    public static function path(): string
    {
        return 'testing-uploads';
    }

    public function title(): string
    {
        return 'Testing uploads';
    }

    public function view(S $s): Node
    {
        return $s->stack([
            $s->form('settings', [
                $s->text('name'),
                $s->upload('logo')->accept('image/*'),
                $s->upload('gallery')->multiple(),
                $s->section(['title' => 'Brand'], [$s->upload('icon')]),
                $s->repeater('slides')->fields([$s->text('title'), $s->upload('image')]),
            ])
                ->record([
                    'name' => 'Shop', 'logo' => 'logos/a.png', 'gallery' => ['g/1.png', 'g/2.png'], 'icon' => 'icons/i.png',
                    'slides' => [['title' => 'One', 'image' => 'slides/one.png']],
                ])
                ->onSubmit(function (ActionCtx $ctx): Effects {
                    static::$submitted = $ctx->form;

                    return Effects::make()->notify('Saved');
                }),
            $s->action('editLogo')->modal('Logo', $s->form('logoForm', [$s->upload('logo')]))
                ->query(fn (): array => ['logo' => 'logos/modal.png']),
        ]);
    }
}
