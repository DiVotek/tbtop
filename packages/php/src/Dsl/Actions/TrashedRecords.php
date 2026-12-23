<?php

namespace Tbtop\Admin\Dsl\Actions;

use Illuminate\Database\Eloquent\Builder;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\SoftDeletingScope;
use Symfony\Component\HttpKernel\Exception\NotFoundHttpException;
use Tbtop\Admin\Dsl\S;
use Tbtop\Admin\Dsl\TableBuilder;

/**
 * The trashed records a restore or force-delete action may touch: rows of the
 * table that holds the action (among its row or bulk actions), read through
 * that table's own query, so its scope (only the user's posts, say) holds,
 * and only rows in the trash. A key from the request outside that is dropped;
 * an action no table over $model holds is a 404.
 */
final class TrashedRecords
{
    /**
     * The keys of $keys that are trashed rows inside the table's query.
     *
     * @param  class-string  $model
     * @param  list<int|string|null>  $keys
     * @return list<int|string>
     */
    public static function keys(S $s, string $action, string $model, array $keys, bool $bulk): array
    {
        $query = self::tableQuery($s, $action, $model, $bulk);
        $keys = array_values(array_filter($keys, static fn ($key): bool => $key !== null));
        if ($keys === []) {
            return [];
        }
        $record = $query->getModel();
        if (! method_exists($record, 'getQualifiedDeletedAtColumn')) {
            throw new NotFoundHttpException("{$model} does not use SoftDeletes.");
        }
        $found = [];
        $trashed = $query->withoutGlobalScope(SoftDeletingScope::class)
            ->whereNotNull($record->getQualifiedDeletedAtColumn())
            ->whereKey($keys);
        foreach ($trashed->pluck($record->getQualifiedKeyName()) as $key) {
            if (is_int($key) || is_string($key)) {
                $found[] = $key;
            }
        }

        return $found;
    }

    /**
     * $record as it is now, when it is still in the trash: the record a page
     * loaded under its own checks, so no key comes from the request. 404 when
     * it was restored, deleted, or its model does not soft-delete.
     */
    public static function record(Model $record): Model
    {
        if (! method_exists($record, 'getQualifiedDeletedAtColumn')) {
            throw new NotFoundHttpException($record::class.' does not use SoftDeletes.');
        }

        return $record->newQuery()->withoutGlobalScope(SoftDeletingScope::class)
            ->whereNotNull($record->getQualifiedDeletedAtColumn())
            ->whereKey($record->getKey())
            ->first() ?? throw new NotFoundHttpException('The record is not in the trash.');
    }

    /** @return Builder<Model> */
    private static function tableQuery(S $s, string $action, string $model, bool $bulk): Builder
    {
        foreach ($s->reachableTables() as $table) {
            $query = $table->queryClosure();
            if ($query === null || ! self::holds($table, $action, $bulk)) {
                continue;
            }
            $builder = $query();
            if ($builder instanceof Builder && $builder->getModel() instanceof $model) {
                return $builder;
            }
        }

        throw new NotFoundHttpException("Action \"{$action}\" belongs to no {$model} table on this page.");
    }

    private static function holds(TableBuilder $table, string $action, bool $bulk): bool
    {
        return $bulk ? $table->hasBulkAction($action) : $table->hasRowAction($action);
    }
}
