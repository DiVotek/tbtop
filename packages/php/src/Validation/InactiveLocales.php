<?php

namespace Tbtop\Admin\Validation;

use Illuminate\Support\Arr;

/**
 * Laravel's validated() rebuilds a translatable field from its per-locale rules
 * (excludeUnvalidatedArrayKeys), so a locale the site no longer edits would be
 * dropped and the save would erase that translation. This puts those keys
 * back: a locale code (en, pt_BR, zh-Hant) whose value is null or of the shape
 * an active locale sent. Anything else, such as `<b>` or an object where the
 * field holds strings, stays out. Same rule as the Go and Node ports.
 */
final class InactiveLocales
{
    private const LOCALE_KEY = '/^[a-z]{2,3}([_-][A-Za-z0-9]{2,8})?$/';

    /**
     * @param  array<string, mixed>  $rules  Expanded rules (Validator::getRules()).
     * @param  array<string, mixed>  $input
     * @param  array<string, mixed>  $validated
     * @return array<string, mixed>
     */
    public static function keep(array $rules, array $input, array $validated): array
    {
        $locales = array_values((array) config('tbtop-admin.content_locales', ['en']));
        $keys = array_keys($rules);
        foreach ($rules as $key => $list) {
            $value = Arr::get($input, (string) $key);
            if (! is_array($value) || ! Arr::has($validated, (string) $key)) {
                continue;
            }
            if (! in_array('array', (array) $list, true) || ! self::isContainer((string) $key, $keys, $locales)) {
                continue;
            }
            foreach (self::inactive($value, $locales) as $locale => $translation) {
                Arr::set($validated, "{$key}.{$locale}", $translation);
            }
        }

        return $validated;
    }

    /**
     * The key's member rules are exactly one per content locale, as
     * RuleWalker writes a translatable field.
     *
     * @param  list<array-key>  $keys
     * @param  list<string>  $locales
     */
    private static function isContainer(string $key, array $keys, array $locales): bool
    {
        $members = [];
        foreach ($keys as $other) {
            if (str_starts_with((string) $other, $key.'.')) {
                $members[] = explode('.', substr((string) $other, strlen($key) + 1))[0];
            }
        }

        return $locales !== [] && array_diff($members, $locales) === [] && array_diff($locales, $members) === [];
    }

    /**
     * @param  array<array-key, mixed>  $value
     * @param  list<string>  $locales
     * @return array<string, mixed>
     */
    private static function inactive(array $value, array $locales): array
    {
        $shape = 'string';
        foreach ($locales as $locale) {
            if (isset($value[$locale])) {
                $shape = get_debug_type($value[$locale]);
                break;
            }
        }
        $kept = [];
        foreach ($value as $locale => $translation) {
            $locale = (string) $locale;
            $fits = $translation === null || get_debug_type($translation) === $shape;
            if (! in_array($locale, $locales, true) && preg_match(self::LOCALE_KEY, $locale) === 1 && $fits) {
                $kept[$locale] = $translation;
            }
        }

        return $kept;
    }
}
