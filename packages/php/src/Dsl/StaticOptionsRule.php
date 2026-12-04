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
 * creatable() gets none — its values are open.
 *
 * Disabled options stay accepted: a record may already hold one. The rule
 * never rejects an empty value — that is `required`'s job — so when the field
 * is neither nullable nor required, '' joins the list ((string) null === '').
 * A list value (checkbox list, multiple select or toggle buttons) is checked
 * per element under `key.*`.
 * A field that already declares its own `in:` rule keeps it alone.
 */
final class StaticOptionsRule
{
    /**
     * The rule for a form field, or null when it has none.
     *
     * @param  list<string>  $entries  The rules already collected for the value key.
     */
    public static function forField(Field $field, array $entries): ?string
    {
        return self::rule(self::fieldValues($field), $entries, ! self::isList($field));
    }

    /**
     * The rule for an inline-editable select column's static options.
     *
     * @param  list<array{value: string, label?: string}>  $options
     * @param  list<string>  $entries
     */
    public static function forOptions(array $options, array $entries): ?string
    {
        return self::rule(array_column($options, 'value'), $entries, true);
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
        if (! ($field instanceof Select || $field instanceof Radio || $field instanceof CheckboxList || $field instanceof ToggleButtons)) {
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
     * $blank: whether a null value may reach the rule — never for a list
     * element, where null is not a choice.
     *
     * @param  list<mixed>|null  $values
     * @param  list<string>  $entries
     */
    private static function rule(?array $values, array $entries, bool $blank): ?string
    {
        if ($values === null || $values === [] || self::declaresIn($entries)) {
            return null;
        }
        $values = array_map('strval', $values);
        if ($blank && ! in_array('', $values, true) && ! self::rejectsNull($entries)) {
            $values[] = '';
        }

        return (string) Rule::in(array_values(array_unique($values)));
    }

    /** @param  list<string>  $entries */
    private static function declaresIn(array $entries): bool
    {
        foreach ($entries as $entry) {
            if (str_starts_with($entry, 'in:')) {
                return true;
            }
        }

        return false;
    }

    /**
     * A null value never reaches `in` here: `nullable` skips it and `required`
     * fails first, ending the attribute's run.
     *
     * @param  list<string>  $entries
     */
    private static function rejectsNull(array $entries): bool
    {
        return in_array('nullable', $entries, true) || in_array('required', $entries, true);
    }
}
