<?php

namespace Tbtop\Admin\Dsl;

/**
 * The `numeric` rule a number input implies, for a number field and an inline
 * number column alike. The client sends text it could not read as a number as
 * typed, so that text fails here instead of being saved.
 */
final class NumericRule
{
    /**
     * $entries plus `numeric` (and `nullable` unless a rule demands a value).
     * Rules that declare `numeric` themselves stay as they are.
     *
     * @param  list<string>  $entries
     * @return list<string>
     */
    public static function apply(array $entries): array
    {
        foreach ($entries as $entry) {
            if (explode(':', $entry, 2)[0] === 'numeric') {
                return $entries;
            }
        }

        return StaticOptionsRule::nullableUnlessDemanded([...$entries, 'numeric']);
    }
}
