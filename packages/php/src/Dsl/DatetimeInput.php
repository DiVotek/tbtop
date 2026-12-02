<?php

namespace Tbtop\Admin\Dsl;

use Illuminate\Support\Carbon;
use Tbtop\Admin\Dsl\Fields\Datetime;
use Throwable;

/**
 * Wire contract: the client submits a datetime field as a UTC instant
 * (2026-12-01T08:00:00.000Z for 10:00 picked in Europe/Kyiv). Eloquent's
 * datetime casts format a parsed string without converting its zone, so
 * $model->update($ctx->form) would store 08:00 and read it back as 08:00 in
 * the app timezone. Every submitted datetime value is therefore rewritten as
 * that instant's wall clock in the app timezone (`Y-m-d H:i:s`), the shape
 * Eloquent writes and reads, before validation and the handler see it.
 *
 * Only values that carry an offset are instants; a naive `Y-m-d H:i:s` is
 * already app-local and anything else passes through for validation to judge.
 */
final class DatetimeInput
{
    private const string INSTANT = '/^\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}(:\d{2}(\.\d+)?)?\s*(Z|[+-]\d{2}:?\d{2})\z/i';

    /**
     * @param  array<array-key, mixed>  $input
     * @param  list<mixed>  $children
     * @return array<array-key, mixed>
     */
    public static function normalize(array $input, array $children): array
    {
        foreach (RuleWalker::fieldsByKey($children) as $key => $field) {
            if ($field instanceof Datetime && ! $field->isTranslatableField()) {
                $input = self::mapAt($input, explode('.', $key));
            }
        }

        return $input;
    }

    /**
     * Rewrites the value at a rule key; `*` is every row of a repeater.
     *
     * @param  array<array-key, mixed>  $data
     * @param  list<string>  $segments
     * @return array<array-key, mixed>
     */
    private static function mapAt(array $data, array $segments): array
    {
        $head = array_shift($segments);
        $keys = $head === '*' ? array_keys($data) : [$head];
        foreach ($keys as $key) {
            if (! array_key_exists($key, $data)) {
                continue;
            }
            if ($segments === []) {
                $data[$key] = self::toAppTime($data[$key]);
            } elseif (is_array($data[$key])) {
                $data[$key] = self::mapAt($data[$key], $segments);
            }
        }

        return $data;
    }

    private static function toAppTime(mixed $value): mixed
    {
        if (! is_string($value) || preg_match(self::INSTANT, $value) !== 1) {
            return $value;
        }
        try {
            return Carbon::parse($value)->setTimezone(date_default_timezone_get())->format('Y-m-d H:i:s');
        } catch (Throwable) {
            return $value;
        }
    }
}
