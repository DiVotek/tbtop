<?php

namespace Tbtop\Admin\Dsl\Actions;

use Illuminate\Database\Eloquent\Model;
use Symfony\Component\HttpKernel\Exception\NotFoundHttpException;
use Tbtop\Admin\Actions\ActionCtx;
use Tbtop\Admin\Actions\Effects;
use Tbtop\Admin\Dsl\ActionBuilder;
use Tbtop\Admin\Dsl\S;

/**
 * Prebuilt force-delete action for soft-deleting models — a danger-styled,
 * confirmed server action over RecordAction that permanently removes a row.
 * It acts only on trashed rows of the table that holds it, read through that
 * table's query (TrashedRecords): a live row, or a key outside the table's
 * scope, is a 404 on a row and skipped in a selection.
 *
 * Returns the configured ActionBuilder so label/icon/confirm/color stay
 * overridable by chaining tbtop's fluent API.
 */
final class ForceDeleteAction
{
    /**
     * @param  class-string  $model  A model using the SoftDeletes trait.
     */
    public static function make(S $s, string $model, string $name = 'forceDelete'): ActionBuilder
    {
        return RecordAction::server(
            $s,
            $name,
            fn (ActionCtx $ctx) => $model::withTrashed()->whereKey(self::rowKey($s, $name, $model, $ctx))->firstOrFail()->forceDelete(),
            Effects::make()->notify(__('tbtop-admin::admin.force_delete.notify.success'))->refreshTable(),
        )->label(__('tbtop-admin::admin.action.force_delete'))->color('danger')->confirm(
            __('tbtop-admin::admin.force_delete.confirm.title'),
            __('tbtop-admin::admin.force_delete.confirm.body'),
        );
    }

    /**
     * @param  class-string  $model  A model using the SoftDeletes trait.
     */
    public static function bulk(S $s, string $model, string $name = 'forceDeleteSelected'): ActionBuilder
    {
        return RecordAction::bulk(
            $s,
            $name,
            // Per model, like make(): a builder forceDelete() skips forceDeleting/forceDeleted.
            fn (ActionCtx $ctx) => $model::withTrashed()->whereKey(TrashedRecords::keys($s, $name, $model, $ctx->selection, true))->get()->each->forceDelete(),
            Effects::make()->notify(__('tbtop-admin::admin.force_delete.notify.bulk_success'))->refreshTable(),
        )->label(__('tbtop-admin::admin.action.force_delete'))->color('danger')->confirm(
            __('tbtop-admin::admin.force_delete.confirm.title'),
            __('tbtop-admin::admin.force_delete.confirm.body'),
        );
    }

    /**
     * Permanently delete $record from its own page, outside a
     * table: the page binds the record it loaded under its own checks, so no key
     * comes from the request. It acts only while the record is in the trash (404
     * otherwise). $tail replaces the default notify (a redirect away, say).
     */
    public static function forRecord(S $s, Model $record, string $name = 'forceDelete', ?Effects $tail = null): ActionBuilder
    {
        return $s->action($name)->handle(function () use ($record, $tail): Effects {
            TrashedRecords::record($record)->forceDelete();

            return $tail ?? Effects::make()->notify(__('tbtop-admin::admin.force_delete.notify.success'));
        })->label(__('tbtop-admin::admin.action.force_delete'))->color('danger')->confirm(
            __('tbtop-admin::admin.force_delete.confirm.title'),
            __('tbtop-admin::admin.force_delete.confirm.body'),
        );
    }

    /** @param  class-string  $model */
    private static function rowKey(S $s, string $name, string $model, ActionCtx $ctx): int|string
    {
        return TrashedRecords::keys($s, $name, $model, [$ctx->key()], false)[0]
            ?? throw new NotFoundHttpException('No trashed record with this key in the table.');
    }
}
