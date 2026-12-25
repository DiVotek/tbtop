<?php

namespace Tbtop\Admin\Testing;

use Tbtop\Admin\Dsl\S;

/**
 * A form's values as the client posts them: the page hands a stored upload
 * over as `{path, url}`, and the client sends back only its path. Values a
 * test filled in are left as they are.
 *
 * @internal
 */
final class PostedValues
{
    /**
     * @param  array<mixed>  $trees
     * @param  array<string, mixed>  $data
     * @return array<string, mixed>
     */
    public static function of(array $trees, string $form, array $data): array
    {
        $node = Wire::named($trees, 'form', $form)[0]['node'] ?? null;
        if ($node === null) {
            return $data;
        }

        return self::scope($data, self::childNodes($node['options'] ?? []), array_keys(S::builtInKindClasses()));
    }

    /**
     * One scope: the form, or one repeater row.
     *
     * @param  array<string, mixed>  $scope
     * @param  list<array<string, mixed>>  $children
     * @param  list<string>  $kinds
     * @return array<string, mixed>
     */
    private static function scope(array $scope, array $children, array $kinds): array
    {
        foreach ($children as $child) {
            $name = $child['name'] ?? null;
            if ($child['kind'] === 'form') {
                continue; // a form of its own, such as a modal's
            }
            if (! is_string($name) || ! in_array($child['kind'], $kinds, true)) {
                $scope = self::scope($scope, self::childNodes($child['options'] ?? []), $kinds);

                continue;
            }
            if (array_key_exists($name, $scope)) {
                $scope[$name] = self::value($child, $scope[$name], $kinds);
            }
        }

        return $scope;
    }

    /**
     * @param  array<string, mixed>  $field
     * @param  list<string>  $kinds
     */
    private static function value(array $field, mixed $value, array $kinds): mixed
    {
        if ($field['kind'] === 'upload') {
            return self::paths($value, ($field['options']['translatable'] ?? false) === true);
        }
        if (! is_array($value)) {
            return $value;
        }
        $nested = self::childNodes($field['options'] ?? []);
        if (! array_is_list($value)) {
            return self::scope($value, $nested, $kinds);
        }

        return array_map(static fn (mixed $row): mixed => is_array($row) ? self::scope($row, $nested, $kinds) : $row, $value);
    }

    private static function paths(mixed $value, bool $translatable): mixed
    {
        if (! is_array($value)) {
            return $value;
        }
        if (is_string($value['path'] ?? null)) {
            return $value['path'];
        }
        if (array_is_list($value) || $translatable) {
            return array_map(static fn (mixed $item): mixed => self::paths($item, false), $value);
        }

        return $value;
    }

    /**
     * The nodes right under a node's options, through any list or map that holds them.
     *
     * @return list<array<string, mixed>>
     */
    private static function childNodes(mixed $options): array
    {
        if (! is_array($options)) {
            return [];
        }
        if (is_string($options['kind'] ?? null) && (array_key_exists('options', $options) || array_key_exists('meta', $options))) {
            return [$options];
        }
        $out = [];
        foreach ($options as $value) {
            array_push($out, ...self::childNodes($value));
        }

        return $out;
    }
}
