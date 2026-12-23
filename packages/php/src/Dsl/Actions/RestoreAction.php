<?php

namespace Tbtop\Admin\Dsl\Actions;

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

    /** @param  class-string  $model */
    private static function rowKey(S $s, string $name, string $model, ActionCtx $ctx): int|string
    {
        return TrashedRecords::keys($s, $name, $model, [$ctx->key()], false)[0]
            ?? throw new NotFoundHttpException('No trashed record with this key in the table.');
    }
}
