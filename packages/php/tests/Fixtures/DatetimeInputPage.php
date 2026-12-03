<?php

namespace Tbtop\Admin\Tests\Fixtures;

use Illuminate\Support\Facades\Schema;
use Tbtop\Admin\Actions\ActionCtx;
use Tbtop\Admin\Actions\Effects;
use Tbtop\Admin\Dsl\Node;
use Tbtop\Admin\Dsl\S;
use Tbtop\Admin\Pages\Page;

/** Datetime fields saved the documented way: $model->update($ctx->form). */
class DatetimeInputPage extends Page
{
    /** @var array<string, mixed>|null */
    public static ?array $submitted = null;

    /** @var array<string, mixed>|null */
    public static ?array $actionForm = null;

    public static function path(): string
    {
        return 'datetime-input';
    }

    public function view(S $s): Node
    {
        // Other tests on this panel run without the table.
        $record = Schema::hasTable('dt_events') ? DtEvent::query()->first()?->toArray() ?? [] : [];

        return $s->stack([
            $s->form('event', [
                $s->datetime('starts_at')->nullable(),
                $s->repeater('slots')->set('fields', [
                    $s->datetime('at')->nullable(),
                ]),
                $s->action('save')->handle(function (ActionCtx $ctx): Effects {
                    static::$actionForm = $ctx->form;

                    return Effects::make();
                }, needs: ['form']),
            ])
                ->record($record)
                ->onSubmit(function (ActionCtx $ctx): Effects {
                    static::$submitted = $ctx->form;
                    DtEvent::query()->firstOrFail()->update(['starts_at' => $ctx->form['starts_at'] ?? null]);

                    return Effects::make();
                }),
        ]);
    }
}
