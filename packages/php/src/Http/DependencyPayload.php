<?php

namespace Tbtop\Admin\Http;

use Illuminate\Http\Request;

/**
 * Reads the client-sent `deps` bag for a dependent async field.
 *
 * The payload is attacker-controlled, so it is filtered against the field's
 * declared dependsOn() list rather than passed through: a query() closure must
 * never receive a key its author did not declare.
 */
final class DependencyPayload
{
    /**
     * A scalar parent arrives as a string. A multi-value parent (multiple
     * select, checkbox list, tags) arrives as a list of strings, a daterange
     * as a map of strings ({from, to}); anything nested deeper is dropped.
     *
     * @param  list<string>  $allowedFields
     * @return array<string, string|array<array-key, string>>
     */
    public static function read(Request $request, array $allowedFields): array
    {
        $deps = $request->input('deps', []);
        if (! is_array($deps) || $allowedFields === []) {
            return [];
        }

        $allowed = array_flip($allowedFields);
        $out = [];
        foreach ($deps as $key => $value) {
            if (! is_string($key) || ! array_key_exists($key, $allowed)) {
                continue;
            }
            $read = self::value($value);
            if ($read !== null) {
                $out[$key] = $read;
            }
        }

        return $out;
    }

    /** @return string|array<array-key, string>|null */
    private static function value(mixed $value): string|array|null
    {
        if (is_scalar($value)) {
            return (string) $value;
        }
        if (! is_array($value)) {
            return null;
        }
        $out = [];
        foreach ($value as $key => $item) {
            if (is_scalar($item)) {
                $out[$key] = (string) $item;
            }
        }

        return array_is_list($value) ? array_values($out) : $out;
    }
}
