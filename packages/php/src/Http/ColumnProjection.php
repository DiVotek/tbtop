<?php

namespace Tbtop\Admin\Http;

use Illuminate\Database\Eloquent\Model;
use Tbtop\Admin\Dsl\Column;
use Tbtop\Admin\Dsl\TableBuilder;
use Tbtop\Admin\I18n\TranslatableValue;

/**
 * Applies per-column server-side projections to a result set.
 *
 * Pipeline order per visible column:
 *   1. translatable  — flatten locale-map to default content locale
 *   2. formatUsing   — arbitrary Closure($value) → $value
 *   3. declarative   — date/datetime/number/money formatting
 *
 * Hidden columns are never processed; editable columns skip steps 2–3.
 */
final class ColumnProjection
{
    /**
     * @param  iterable<int, mixed>  $rows
     * @return list<mixed>
     */
    public static function apply(TableBuilder $table, iterable $rows): array
    {
        $columns = $table->visibleColumns();
        $recordUrl = $table->recordUrlResolver();
        $valueColumns = self::valueColumns($columns);
        $meta = self::metaColumns($columns);
        $groupsColumn = $table->getGroupsColumn();
        $marksTrashed = $table->hasTrashedMarker();

        $out = [];
        foreach ($rows as $row) {
            $projected = self::projectRow($row, $valueColumns);
            self::attachKey($projected, $row);
            self::attachGroupKey($projected, $row, $groupsColumn);
            if ($marksTrashed && $row instanceof Model && method_exists($row, 'trashed')) {
                data_set($projected, '_trashed', (bool) $row->trashed());
            }
            if ($recordUrl !== null) {
                data_set($projected, '_recordUrl', $recordUrl($row));
            }
            self::attachTooltips($projected, $row, $meta);
            self::attachDescriptions($projected, $row, $meta);
            $out[] = $projected;
        }

        return $out;
    }

    /**
     * The record key under `_key`, which no column can claim: a declared `id`
     * column with a format or link overwrites `id`, and a model keyed otherwise
     * (uuid, custom $primaryKey) ships no `id` at all. The client identifies
     * rows by `_key` for selection, reorder, inline edit and row actions.
     */
    private static function attachKey(mixed &$projected, mixed $row): void
    {
        $key = $row instanceof Model ? $row->getKey() : data_get($row, 'id');
        if ($key !== null) {
            data_set($projected, '_key', $key);
        }
    }

    /**
     * groups() may name a column that is hidden or never declared; the client
     * partitions rows by row[column], so the allowlist must still carry its raw
     * value. The author named it in the DSL, which is what authorizes it.
     */
    private static function attachGroupKey(mixed &$projected, mixed $row, ?string $column): void
    {
        if ($column === null) {
            return;
        }
        if (is_array($projected)) {
            $projected[$column] ??= data_get($row, $column);

            return;
        }
        if (data_get($projected, $column) === null) {
            data_set($projected, $column, data_get($row, $column));
        }
    }

    /**
     * Per-row meta: for each visible column with a closure tooltip, resolve it
     * against the original row and collect non-empty scalars under a flat
     * `_tooltips` map keyed by (possibly dotted) column name. Omitted entirely
     * when nothing resolves.
     *
     * @param  list<Column>  $columns
     */
    private static function attachTooltips(mixed &$projected, mixed $row, array $columns): void
    {
        $tooltips = [];
        foreach ($columns as $col) {
            $resolver = $col->tooltipResolver();
            if ($resolver === null) {
                continue;
            }
            $value = $resolver($row);
            if (is_scalar($value) && $value !== '') {
                $tooltips[$col->name] = (string) $value;
            }
        }
        if ($tooltips !== []) {
            data_set($projected, '_tooltips', $tooltips);
        }
    }

    /**
     * Per-row meta: for each visible column with a closure description, resolve
     * it against the original row and collect non-empty scalars under a flat
     * `_descriptions` map keyed by (possibly dotted) column name. Omitted
     * entirely when nothing resolves. Does not write into `row[name]`.
     *
     * @param  list<Column>  $columns
     */
    private static function attachDescriptions(mixed &$projected, mixed $row, array $columns): void
    {
        $descriptions = [];
        foreach ($columns as $col) {
            $resolver = $col->descriptionResolver();
            if ($resolver === null) {
                continue;
            }
            $value = $resolver($row);
            if (is_scalar($value) && $value !== '') {
                $descriptions[$col->name] = (string) $value;
            }
        }
        if ($descriptions !== []) {
            data_set($projected, '_descriptions', $descriptions);
        }
    }

    /**
     * Group parents are display-only: project their children instead.
     *
     * @param  list<Column>  $columns
     * @return list<Column>
     */
    private static function valueColumns(array $columns): array
    {
        $out = [];
        foreach ($columns as $col) {
            $children = $col->groupColumns();
            foreach ($children === [] ? [$col] : $children as $leaf) {
                $out[] = $leaf;
            }
        }

        return $out;
    }

    /**
     * Tooltip/description resolvers live on parents and on group children.
     *
     * @param  list<Column>  $columns
     * @return list<Column>
     */
    private static function metaColumns(array $columns): array
    {
        $out = [];
        foreach ($columns as $col) {
            $out[] = $col;
            foreach ($col->groupColumns() as $child) {
                $out[] = $child;
            }
        }

        return $out;
    }

    /**
     * Eloquent models project to a plain array; other rows project to a fresh
     * object. In both cases the output is an allowlist of the record key and
     * visible declared columns, never the complete database row.
     *
     * @param  list<Column>  $columns
     */
    private static function projectRow(mixed $row, array $columns): mixed
    {
        if ($row instanceof Model) {
            return self::projectModelToArray($row, $columns);
        }

        return self::projectToObject($row, $columns);
    }

    /**
     * Build output from the model's array form. Translatable columns read the raw
     * locale map (bypassing the flattening accessor); the rest read from the
     * toArray result via data_get, so dotted relation columns (location.name)
     * resolve the nested value, matching the query-builder path. The resolved
     * value is written back under the flat dotted key the client reads.
     *
     * @param  list<Column>  $columns
     * @return array<string, mixed>
     */
    private static function projectModelToArray(Model $row, array $columns): array
    {
        $sourceRow = $row->toArray();
        $keyName = $row->getKeyName();
        $out = [$keyName => $row->getKey()];
        foreach ($columns as $col) {
            $name = $col->name;
            $linkResolver = $col->linkResolver();
            if ($linkResolver !== null) {
                $out[$name] = $linkResolver($row);

                continue;
            }
            $source = $col->isTranslatable()
                ? self::rawAttribute($row, $name)
                : data_get($sourceRow, $name);
            $out[$name] = self::computeValue($col, $source, $row);
        }

        return $out;
    }

    /**
     * @param  list<Column>  $columns
     */
    private static function projectToObject(mixed $row, array $columns): mixed
    {
        $out = new \stdClass;
        $id = data_get($row, 'id');
        if ($id !== null) {
            $out->id = $id;
        }
        foreach ($columns as $col) {
            $name = $col->name;
            $linkResolver = $col->linkResolver();
            if ($linkResolver !== null) {
                data_set($out, $name, $linkResolver($row));

                continue;
            }
            $raw = data_get($row, $name);
            $value = self::computeValue($col, $raw, $row);
            data_set($out, $name, $value);
        }

        return $out;
    }

    /**
     * translatable → formatUsing → declarative kind format. Editable columns
     * stop after the translatable step: the inline editor needs the stored
     * value (a formatted "1,234.56" cannot be edited as a number), and the
     * cell displays raw value + affix instead of a formatted string.
     */
    private static function computeValue(Column $col, mixed $value, mixed $row): mixed
    {
        if ($col->isTranslatable()) {
            $value = TranslatableValue::pick($value);
        }
        if ($col->isEditable()) {
            return $value;
        }
        $fmt = $col->getFormatUsing();
        if ($fmt !== null) {
            return $fmt($value, $row);
        }

        return self::applyKindFormat($col, $value);
    }

    /** Pre-accessor, pre-cast value: the stored JSON map for Spatie + array-cast. */
    private static function rawAttribute(Model $row, string $name): mixed
    {
        return $row->getRawOriginal($name);
    }

    private static function applyKindFormat(Column $col, mixed $value): mixed
    {
        return KindFormat::apply($col->getKind() ?? '', $col->getKindMeta(), $value);
    }
}
