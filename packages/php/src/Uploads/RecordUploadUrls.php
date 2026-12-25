<?php

namespace Tbtop\Admin\Uploads;

use Tbtop\Admin\Dsl\Fields\Upload;
use Tbtop\Admin\Dsl\RecordDefaults;
use Tbtop\Admin\Dsl\StructureWalk;

/**
 * UploadFieldUrl::applyToRecord() over a whole form: its own uploads and those
 * in repeater rows, so a stored file shows its preview wherever it sits.
 */
final class RecordUploadUrls
{
    /**
     * @param  array<string, mixed>  $record
     * @param  list<mixed>  $children  the form's included children
     * @param  array<string, string>  $pageParams
     * @return array<string, mixed>
     */
    public static function apply(array $record, array $children, ?string $pageRouteName, array $pageParams = []): array
    {
        return self::scope($record, $children, $pageRouteName, $pageParams, true);
    }

    /**
     * One scope: the form (an absent upload ships as null) or one repeater row.
     *
     * @param  array<string, mixed>  $record
     * @param  list<mixed>  $children
     * @param  array<string, string>  $pageParams
     * @return array<string, mixed>
     */
    private static function scope(array $record, array $children, ?string $pageRouteName, array $pageParams, bool $top): array
    {
        $uploads = [];
        foreach (RecordDefaults::topLevelFields($children) as $field) {
            $present = array_key_exists($field->name, $record);
            if ($field instanceof Upload) {
                if ($present || $top) {
                    $uploads[] = $field;
                }

                continue;
            }
            $rows = StructureWalk::descendants($field);
            if ($rows !== [] && $present && is_array($record[$field->name])) {
                $record[$field->name] = self::rows($record[$field->name], $rows, $pageRouteName, $pageParams);
            }
        }

        return UploadFieldUrl::applyToRecord($record, $uploads, $pageRouteName, $pageParams);
    }

    /**
     * @param  array<mixed>  $value
     * @param  list<mixed>  $rows
     * @param  array<string, string>  $pageParams
     * @return array<mixed>
     */
    private static function rows(array $value, array $rows, ?string $pageRouteName, array $pageParams): array
    {
        if (! array_is_list($value)) {
            return self::scope($value, $rows, $pageRouteName, $pageParams, false);
        }

        return array_map(
            static fn (mixed $row): mixed => is_array($row) ? self::scope($row, $rows, $pageRouteName, $pageParams, false) : $row,
            $value,
        );
    }
}
