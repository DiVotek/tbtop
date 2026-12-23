<?php

namespace Tbtop\Admin\Dsl\Actions;

use Illuminate\Database\Eloquent\Model;
use LogicException;
use Symfony\Component\HttpKernel\Exception\NotFoundHttpException;
use Tbtop\Admin\Actions\ActionCtx;
use Tbtop\Admin\Actions\Effects;
use Tbtop\Admin\Dsl\ActionBuilder;
use Tbtop\Admin\Dsl\S;

/**
 * Prebuilt restore action for soft-deleting models — a server action over
 * RecordAction that brings a trashed row back. It acts only on trashed rows
 * of the table that holds it, read through that table's query (TrashedRecords):
 * a key outside the table's scope is a 404 on a row and skipped in a selection.
 *
 * Returns the configured ActionBuilder so label/icon/color stay overridable
 * by chaining tbtop's fluent API.
 */
final class RestoreAction
{
    /**
     * @param  class-string  $model  A model using the SoftDeletes trait.
     */
    public static function make(S $s, string $model, string $name = 'restore'): ActionBuilder
    {
        return RecordAction::server(
            $s,
            $name,
            fn (ActionCtx $ctx) => $model::withTrashed()->whereKey(self::rowKey($s, $name, $model, $ctx))->firstOrFail()->restore(),
            Effects::make()->notify(__('tbtop-admin::admin.restore.notify.success'))->refreshTable(),
        )->label(__('tbtop-admin::admin.action.restore'))->color('gray');
    }

    /**
     * @param  class-string  $model  A model using the SoftDeletes trait.
     */
    public static function bulk(S $s, string $model, string $name = 'restoreSelected'): ActionBuilder
    {
        return RecordAction::bulk(
            $s,
            $name,
            // Per model, like make(): a builder restore() skips restoring/restored.
            fn (ActionCtx $ctx) => $model::withTrashed()->whereKey(TrashedRecords::keys($s, $name, $model, $ctx->selection, true))->get()->each->restore(),
            Effects::make()->notify(__('tbtop-admin::admin.restore.notify.bulk_success'))->refreshTable(),
        )->label(__('tbtop-admin::admin.action.restore'))->color('gray');
    }

    /**
     * Restore $record from its own page, outside a
     * table: the page binds the record it loaded under its own checks, so no key
     * comes from the request. It acts only while the record is in the trash (404
     * otherwise). $tail replaces the default notify (a redirect away, say).
     */
    public static function forRecord(S $s, Model $record, string $name = 'restore', ?Effects $tail = null): ActionBuilder
    {
        return $s->action($name)->handle(function () use ($record, $tail): Effects {
            $found = TrashedRecords::record($record);
            if (! method_exists($found, 'restore')) {
                throw new LogicException($found::class.' has no restore().');
            }
            $found->restore();

            return $tail ?? Effects::make()->notify(__('tbtop-admin::admin.restore.notify.success'));
        })->label(__('tbtop-admin::admin.action.restore'))->color('gray');
    }

    /** @param  class-string  $model */
    private static function rowKey(S $s, string $name, string $model, ActionCtx $ctx): int|string
    {
        return TrashedRecords::keys($s, $name, $model, [$ctx->key()], false)[0]
            ?? throw new NotFoundHttpException('No trashed record with this key in the table.');
    }
}
