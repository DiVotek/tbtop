<?php

namespace Tbtop\Admin\Dsl;

/**
 * Declared keys only, scalars cast to string, a multi-value parent as its
 * list (a daterange as its map) of strings — the one dep shape every
 * record-seeded closure sees, at build time and per endpoint request.
 * Booleans use "1"/"0" on both PHP and the client so false remains a value.
 * Empty strings drop out: client readDeps() omits them, and keeping them
 * would desync seeded initialDeps from the key a mounting region computes.
 *
 * A translatable field's record value is a locale map, never a scalar, so a
 * dependency on one is declared per locale ("title.en") and resolved through
 * the map here — matching readDeps() on the client, which does the same for
 * the live payload.
 */
final class DependencyFilter
{
    /**
     * @param  list<string>  $declared
     * @param  array<string, mixed>  $bag
     * @return array<string, string|array<array-key, string>>
     */
    public static function filter(array $declared, array $bag): array
    {
        $out = [];
        foreach ($declared as $field) {
            $value = self::value(self::resolve($bag, $field));
            if ($value !== '' && $value !== []) {
                $out[$field] = $value;
            }
        }

        return $out;
    }

    /**
     * A scalar as a string; a multi-value parent (multiple select, checkbox
     * list, tags) as its list of strings and a daterange as its map of
     * strings, empty entries dropped, as the client's readDeps() sends them.
     *
     * @return string|array<array-key, string>
     */
    private static function value(mixed $value): string|array
    {
        if (! is_array($value)) {
            return self::scalar($value);
        }
        $out = array_filter(array_map(self::scalar(...), $value), fn (string $item) => $item !== '');

        return array_is_list($value) ? array_values($out) : $out;
    }

    private static function scalar(mixed $value): string
    {
        if (! is_scalar($value)) {
            return '';
        }

        return is_bool($value) ? ($value ? '1' : '0') : (string) $value;
    }

    /** @param  array<string, mixed>  $bag */
    private static function resolve(array $bag, string $field): mixed
    {
        if (array_key_exists($field, $bag)) {
            return $bag[$field];
        }

        $dot = strpos($field, '.');

        if ($dot === false || $dot === 0) {
            return null;
        }

        $parent = $bag[substr($field, 0, $dot)] ?? null;

        return is_array($parent) ? ($parent[substr($field, $dot + 1)] ?? null) : null;
    }
}
