<?php

namespace Tbtop\Admin\Dsl;

use Illuminate\Validation\Rule;
use Tbtop\Admin\Dsl\Fields\CheckboxList;
use Tbtop\Admin\Dsl\Fields\Field;
use Tbtop\Admin\Dsl\Fields\Radio;
use Tbtop\Admin\Dsl\Fields\Select;
use Tbtop\Admin\Dsl\Fields\ToggleButtons;

/**
 * The `in` rule a fixed option list implies: a select, radio, checkbox list or
 * toggle buttons with static options() accepts only those values, and so does
 * an inline select column. A select whose options come from query() or that is
 * creatable(), a field with allowAnyValue(), and one that declares its own
 * `in:` rule get none.
 *
 * Disabled options stay accepted: a record may already hold one. An empty
 * value stays legal unless a rule demands one: `nullable` joins the rules when
 * none of nullable/required/filled/present/accepted is there (a conditional
 * required_if still lets a hidden field send null). A list value (checkbox
 * list, multiple select or toggle buttons) is checked per element under
 * `key.*` — RuleWalker splits the list.
 */
final class StaticOptionsRule
{
    private const DEMANDS_VALUE = ['nullable', 'required', 'filled', 'present', 'accepted'];

    /**
     * $entries plus the rules the field's static options imply.
     *
     * @param  list<string>  $entries
     * @return list<string>
     */
    public static function forField(Field $field, array $entries): array
    {
        return self::apply(self::fieldValues($field), $entries);
    }

    /**
     * $entries plus the rules an inline select column's options imply.
     *
     * @param  list<array{value: string, label?: string}>  $options
     * @param  list<string>  $entries
     * @return list<string>
     */
    public static function forOptions(array $options, array $entries): array
    {
        return self::apply(array_column($options, 'value'), $entries);
    }

    /** Whether the field's value is a list, each element checked under `key.*`. */
    public static function isList(Field $field): bool
    {
        return $field instanceof CheckboxList
            || (($field instanceof Select || $field instanceof ToggleButtons) && $field->isMultiple());
    }

    /** @return list<string>|null */
    private static function fieldValues(Field $field): ?array
    {
        $fixed = $field instanceof Select || $field instanceof Radio || $field instanceof CheckboxList || $field instanceof ToggleButtons;
        if (! $fixed || $field->isAnyValueAllowed()) {
            return null;
        }
        $options = $field->toNode()->options;
        if (($options['async'] ?? false) === true || isset($options['create'])) {
            return null;
        }
        $list = $options['options'] ?? null;

        return is_array($list) ? array_column($list, 'value') : null;
    }

    /**
     * @param  list<mixed>|null  $values
     * @param  list<string>  $entries
     * @return list<string>
     */
    private static function apply(?array $values, array $entries): array
    {
        if ($values === null || $values === [] || self::hasRule($entries, ['in'])) {
            return $entries;
        }
        $entries = self::nullableUnlessDemanded($entries);
        $entries[] = (string) Rule::in(array_values(array_unique(array_map('strval', $values))));

        return $entries;
    }

    /**
     * $entries plus `nullable` unless one of nullable/required/filled/present/
     * accepted is there, so an empty value (null) stays legal. RuleWalker uses
     * it for every list value too: the client submits null for a list it emptied.
     *
     * @param  list<string>  $entries
     * @return list<string>
     */
    public static function nullableUnlessDemanded(array $entries): array
    {
        if (! self::hasRule($entries, self::DEMANDS_VALUE)) {
            $entries[] = 'nullable';
        }

        return $entries;
    }

    /**
     * @param  list<string>  $entries
     * @param  list<string>  $names
     */
    private static function hasRule(array $entries, array $names): bool
    {
        foreach ($entries as $entry) {
            if (in_array(explode(':', $entry, 2)[0], $names, true)) {
                return true;
            }
        }

        return false;
    }
}
