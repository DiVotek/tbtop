<?php

namespace Tbtop\Admin\Dsl;

use Illuminate\Contracts\Validation\ValidationRule;
use InvalidArgumentException;
use LogicException;
use Tbtop\Admin\Dsl\Fields\Date;
use Tbtop\Admin\Dsl\Fields\Daterange;
use Tbtop\Admin\Dsl\Fields\Field;
use Tbtop\Admin\Dsl\Fields\Number;
use Tbtop\Admin\Dsl\Fields\Richtext;
use Tbtop\Admin\Dsl\Fields\Select;
use Tbtop\Admin\Dsl\Fields\Upload;
use Tbtop\Admin\Validation\DaterangeOrder;
use Tbtop\Admin\Validation\EmbedsRule;
use Tbtop\Admin\Validation\IssuedUploadPath;

final class RuleWalker
{
    /**
     * Whole-field rules. Laravel's implicit family (`required*`, `missing*`,
     * `prohibited*`, `filled`) inspects the key, so on `field.*` it never runs for `[]`.
     * `distinct` is not one: it compares sibling `field.*` values, so on `field` it always passes.
     */
    private const FIELD_LEVEL = ['nullable', 'array', 'min', 'max', 'size', 'between', 'present', 'filled'];

    private const FIELD_LEVEL_PREFIXES = ['required', 'missing', 'prohibited'];

    /**
     * Walks a structure tree collecting Laravel validation rules from fields.
     * Accepts Field instances; a field already serialized with ->toNode()
     * throws, since a Node no longer carries the rules to collect.
     * Repeater sub-fields become `parent.*.child` rules.
     * Translatable fields become `field.locale` dotted rules per locale.
     * A richtext with embeds() adds one EmbedsRule object to each of its keys.
     *
     * @param  list<mixed>  $children
     * @return array<string, list<string|ValidationRule>>
     */
    public static function collect(array $children, string $prefix = ''): array
    {
        $rules = [];
        foreach (self::fieldsByKey($children, $prefix) as $key => $field) {
            foreach (self::fromField($field, substr($key, 0, -strlen($field->name))) as $ruleKey => $entry) {
                $rules[$ruleKey] = $entry;
            }
        }

        return $rules;
    }

    /**
     * $rules (from collect() over the same $children) with every Upload value
     * key held to IssuedUploadPath: a path one of $records already stores under
     * that key — any repeater row, any list item — or one issued to this
     * session. A richtext's EmbedsRule is bound the same way, so an Upload
     * inside an embed accepts the paths its stored documents already hold.
     *
     * @param  array<string, list<string|ValidationRule>>  $rules
     * @param  list<mixed>  $children
     * @param  array<string, mixed>  ...$records  What the submitter may already see: the form's record, a modal's loaded data.
     * @return array<string, list<string|ValidationRule>>
     */
    public static function bindUploadPaths(array $rules, array $children, array ...$records): array
    {
        foreach (self::fieldsByKey($children) as $key => $field) {
            if ($field instanceof Upload) {
                $rules = self::bindUpload($rules, $field, $key, $records);
            } elseif ($field instanceof Richtext && $field->getEmbeds() !== []) {
                $rules = self::bindEmbeds($rules, $field, $key, $records);
            }
        }

        return $rules;
    }

    /**
     * Whether bindUploadPaths() has anything to bind in $children: an Upload,
     * or a richtext with embeds (which may hold one).
     *
     * @param  list<mixed>  $children
     */
    public static function hasUploadPaths(array $children): bool
    {
        foreach (self::fieldsByKey($children) as $field) {
            if ($field instanceof Upload || ($field instanceof Richtext && $field->getEmbeds() !== [])) {
                return true;
            }
        }

        return false;
    }

    /**
     * @param  array<string, list<string|ValidationRule>>  $rules
     * @param  list<array<string, mixed>>  $records
     * @return array<string, list<string|ValidationRule>>
     */
    private static function bindUpload(array $rules, Upload $field, string $key, array $records): array
    {
        foreach (self::valueKeys($field, $key) as $valueKey) {
            $valueKey .= $field->isMultiple() ? '.*' : '';
            self::assertCollected($rules, $valueKey);
            $stored = IssuedUploadPath::pathsIn(self::storedValues($records, $valueKey));
            $rules[$valueKey][] = new IssuedUploadPath($field->name, $stored);
        }

        return $rules;
    }

    /**
     * @param  array<string, list<string|ValidationRule>>  $rules
     * @param  list<array<string, mixed>>  $records
     * @return array<string, list<string|ValidationRule>>
     */
    private static function bindEmbeds(array $rules, Richtext $field, string $key, array $records): array
    {
        foreach (self::valueKeys($field, $key) as $valueKey) {
            self::assertCollected($rules, $valueKey);
            $stored = self::storedValues($records, $valueKey);
            $rules[$valueKey] = array_map(
                static fn (string|ValidationRule $rule): string|ValidationRule => $rule instanceof EmbedsRule ? $rule->boundTo($stored) : $rule,
                $rules[$valueKey],
            );
        }

        return $rules;
    }

    /** @return list<string> */
    private static function valueKeys(Field $field, string $key): array
    {
        return $field->isTranslatableField()
            ? array_map(static fn (string $locale): string => "{$key}.{$locale}", self::contentLocales())
            : [$key];
    }

    /**
     * Fail closed: a key collect() did not emit would leave the value unbound.
     *
     * @param  array<string, list<string|ValidationRule>>  $rules
     */
    private static function assertCollected(array $rules, string $valueKey): void
    {
        if (! isset($rules[$valueKey])) {
            throw new LogicException("No rules for upload key '{$valueKey}'; collect() and bindUploadPaths() disagree.");
        }
    }

    /**
     * @param  list<array<string, mixed>>  $records
     * @return list<mixed>
     */
    private static function storedValues(array $records, string $valueKey): array
    {
        return array_map(static fn (array $record): mixed => data_get($record, $valueKey), $records);
    }

    /**
     * Every field collect() reads, keyed by its own rule key: a repeater row's
     * field as `parent.*.child`, after its parent. A translatable field's keys
     * (`name.locale`) are its own, so its children are not walked.
     *
     * @param  list<mixed>  $children
     * @return array<string, Field>
     */
    public static function fieldsByKey(array $children, string $prefix = ''): array
    {
        $out = [];
        foreach (self::fields($children) as $field) {
            $key = $prefix.$field->name;
            $out[$key] = $field;
            if (! $field->isTranslatableField()) {
                $out += self::fieldsByKey($field->childFields(), $key.'.*.');
            }
        }

        return $out;
    }

    /**
     * The fields a form submits, in order: included ones only, layout nodes
     * walked through, a container field (repeater, keyvalue) as one entry.
     *
     * @param  list<mixed>  $children
     * @return list<Field>
     */
    public static function fields(array $children): array
    {
        $fields = [];
        foreach ($children as $child) {
            if (! ChildInclusion::isConditionMet($child)) {
                continue;
            }
            if ($child instanceof Field) {
                $fields[] = $child;
            } elseif ($child instanceof Node) {
                self::assertNotSerializedField($child);
                $fields = [...$fields, ...self::fields(StructureWalk::descendants($child))];
            }
        }

        return $fields;
    }

    /**
     * A field that reached the walk as a Node has already been serialized: its
     * rule list is gone (a Node carries only constraints) and a repeater's
     * sub-fields would be collected without the `name.*.` prefix. Both leave the
     * validated payload silently different from the rendered form, so refuse.
     */
    private static function assertNotSerializedField(Node $node): void
    {
        if ($node->name === null) {
            return; // Field::toNode() always carries a name; an unnamed Node is a custom display block sharing the kind
        }
        $fieldClass = S::builtInKindClasses()[$node->kind] ?? null;
        if ($fieldClass === null) {
            return;
        }
        $builder = substr($fieldClass, strrpos($fieldClass, '\\') + 1);
        $name = $node->name ?? '(unnamed)';

        throw new InvalidArgumentException(
            "Field \"{$name}\" (kind \"{$node->kind}\") was serialized with ->toNode() before validation could read it; ".
            "pass the {$builder} builder itself so its rules are collected."
        );
    }

    /** @param  Field  $field @return array<string, list<string|ValidationRule>> */
    private static function fromField(Field $field, string $prefix): array
    {
        if ($field instanceof Upload && $field->isTranslatableField()) {
            return self::fromTranslatableUploadField($field, $prefix);
        }
        if ($field->isTranslatableField()) {
            return self::fromTranslatableField($field, $prefix);
        }
        if ($field instanceof Upload) {
            return self::fromUploadField($field, $prefix);
        }

        $key = $prefix.$field->name;
        // Rule-less fields get a permissive baseline so validate()
        // still includes them in the validated payload.
        $own = $field instanceof Number ? NumericRule::apply($field->ruleEntries()) : $field->ruleEntries();
        $entries = StaticOptionsRule::forField($field, $own);
        // A checkbox list / toggle buttons splits only when its options imply `in`:
        // its declared rules otherwise keep applying to the whole value.
        if (StaticOptionsRule::isList($field) && ($field instanceof Select || $entries !== $own)) {
            return self::fromListField($field, $key, $entries);
        }

        return [$key => self::withTemporalRules($field, self::withEmbedsRule($field, $entries === [] ? ['nullable'] : $entries))];
    }

    /**
     * A date's minDate()/maxDate() and a daterange's order, checked on the
     * server too: the picker enforces them, a crafted request does not.
     *
     * @param  list<string|ValidationRule>  $entries
     * @return list<string|ValidationRule>
     */
    private static function withTemporalRules(Field $field, array $entries): array
    {
        if ($field instanceof Daterange) {
            return [...$entries, new DaterangeOrder];
        }
        if (! $field instanceof Date) {
            return $entries;
        }
        $options = $field->toNode()->options;
        $bounds = array_values(array_filter([
            is_string($options['minDate'] ?? null) ? 'after_or_equal:'.$options['minDate'] : null,
            is_string($options['maxDate'] ?? null) ? 'before_or_equal:'.$options['maxDate'] : null,
        ]));
        if ($bounds === []) {
            return $entries;
        }
        // A date carries no rule objects; an empty value still needs no bound.
        $strings = array_values(array_filter($entries, is_string(...)));

        return [...StaticOptionsRule::nullableUnlessDemanded($strings), ...$bounds];
    }

    /**
     * A list value — a multiple select, checkbox list or multiple toggle
     * buttons: `array` plus the field-level rules on `key`, the rest (the
     * static-options `in` among them) on each element under `key.*`.
     *
     * @param  list<string>  $entries
     * @return array<string, list<string>>
     */
    private static function fromListField(Field $field, string $key, array $entries): array
    {
        $fieldRules = ['array'];
        $elementRules = [];

        foreach ($entries as $entry) {
            $name = str_contains($entry, ':') ? substr($entry, 0, strpos($entry, ':')) : $entry;
            if (! self::isFieldLevel($name)) {
                $elementRules[] = $entry;
            } elseif ($entry !== 'array') {
                $fieldRules[] = $entry;
            }
        }

        $rules = [$key => StaticOptionsRule::nullableUnlessDemanded($fieldRules)];
        if ($elementRules !== []) {
            $rules[$key.'.*'] = $elementRules;
        }

        return $rules;
    }

    /**
     * Upload values are path strings. Single upload defaults to
     * `nullable|string`; multiple splits field-level rules (`array`, `max`,
     * `required`, …) from element-level rules (`string` + anything else).
     * Auto-injects `max:{maxFiles}` for multiple uploads when not declared.
     *
     * @return array<string, list<string>>
     */
    private static function fromUploadField(Upload $field, string $prefix): array
    {
        $key = $prefix.$field->name;
        $entries = $field->ruleEntries();

        if (! $field->isMultiple()) {
            return [$key => self::singleUploadRules($entries)];
        }

        return self::multipleUploadRules($field, $key, $entries);
    }

    /**
     * @return array<string, list<string>>
     */
    private static function fromTranslatableUploadField(Upload $field, string $prefix): array
    {
        $key = $prefix.$field->name;
        $locales = self::contentLocales();
        $default = self::defaultContentLocale($locales);
        $fieldRules = $field->ruleEntries();
        $overrides = $field->localeRuleEntries();
        $rules = [$key => ['nullable', 'array']];

        foreach ($locales as $locale) {
            $dotKey = "{$key}.{$locale}";
            $entries = $overrides[$locale] ?? ($locale === $default ? $fieldRules : ['nullable']);
            if (! $field->isMultiple()) {
                $rules[$dotKey] = self::singleUploadRules($entries);

                continue;
            }
            $rules += self::multipleUploadRules($field, $dotKey, $entries);
        }

        return $rules;
    }

    /**
     * @param  list<string>  $entries
     * @return array<string, list<string>>
     */
    private static function multipleUploadRules(Upload $field, string $key, array $entries): array
    {
        $fieldRules = ['array'];
        $elementRules = ['string'];
        $hasMax = false;

        foreach ($entries as $entry) {
            $name = str_contains($entry, ':') ? substr($entry, 0, strpos($entry, ':')) : $entry;
            if (! self::isFieldLevel($name)) {
                $elementRules[] = $entry;

                continue;
            }
            if ($entry !== 'array') {
                $fieldRules[] = $entry;
            }
            $hasMax = $hasMax || $name === 'max';
        }

        if (! $hasMax) {
            $maxFiles = $field->toNode()->options['maxFiles'] ?? null;
            if (is_int($maxFiles)) {
                $fieldRules[] = "max:{$maxFiles}";
            }
        }

        return [
            $key => StaticOptionsRule::nullableUnlessDemanded($fieldRules),
            $key.'.*' => $elementRules,
        ];
    }

    private static function isFieldLevel(string $name): bool
    {
        if (in_array($name, self::FIELD_LEVEL, true)) {
            return true;
        }
        foreach (self::FIELD_LEVEL_PREFIXES as $prefix) {
            if (str_starts_with($name, $prefix)) {
                return true;
            }
        }

        return false;
    }

    /**
     * @param  list<string>  $entries
     * @return list<string>
     */
    private static function singleUploadRules(array $entries): array
    {
        if ($entries === []) {
            return ['nullable', 'string'];
        }
        if (in_array('string', $entries, true)) {
            return $entries;
        }

        return [...$entries, 'string'];
    }

    /**
     * Expand a translatable field into per-locale dotted rules.
     * Default locale gets the field's own rules; others get 'nullable' baseline
     * unless overridden via rulesForLocale(). The embeds rule joins every locale.
     *
     * @return array<string, list<string|ValidationRule>>
     */
    private static function fromTranslatableField(Field $field, string $prefix): array
    {
        $key = $prefix.$field->name;
        $locales = self::contentLocales();
        $default = self::defaultContentLocale($locales);
        $fieldRules = $field->ruleEntries();
        $overrides = $field->localeRuleEntries();
        $rules = [$key => ['nullable', 'array']];

        foreach ($locales as $locale) {
            $dotKey = "{$key}.{$locale}";
            if (isset($overrides[$locale])) {
                $entries = $overrides[$locale];
            } elseif ($locale === $default) {
                $entries = $fieldRules === [] ? ['nullable'] : $fieldRules;
            } else {
                $entries = ['nullable'];
            }
            $rules[$dotKey] = self::withEmbedsRule($field, $entries);
        }

        return $rules;
    }

    /**
     * One rule object per key, never dotted wildcard keys into the document:
     * those would turn the field into a container for declaredKeysOnly().
     *
     * @param  list<string>  $entries
     * @return list<string|ValidationRule>
     */
    private static function withEmbedsRule(Field $field, array $entries): array
    {
        if (! $field instanceof Richtext || $field->getEmbeds() === []) {
            return $entries;
        }

        return [...$entries, new EmbedsRule($field)];
    }

    /**
     * Walks the same tree as collect(), producing validator `attributes` for
     * fields that set ->label() — so error messages show the label instead of
     * the raw field name. Keyed identically to collect() for translatable and
     * repeater fields; fields without a label are omitted (Laravel falls back
     * to its own humanized name).
     *
     * @param  list<mixed>  $children
     * @return array<string, string>
     */
    public static function collectAttributes(array $children, string $prefix = ''): array
    {
        $attributes = [];
        foreach (self::fields($children) as $field) {
            foreach (self::attributesFromField($field, $prefix) as $key => $label) {
                $attributes[$key] = $label;
            }
        }

        return $attributes;
    }

    /** @return array<string, string> */
    private static function attributesFromField(Field $field, string $prefix): array
    {
        $key = $prefix.$field->name;
        $label = $field->labelText();

        $attributes = $field->isTranslatableField()
            ? self::translatableAttributes($key, $label)
            : self::plainAttributes($key, $label);
        $attributes += self::elementAttributes($field, $attributes);

        $subFields = $field->childFields();
        if ($subFields !== []) {
            $attributes += self::collectAttributes($subFields, $key.'.*.');
        }

        return $attributes;
    }

    /**
     * A list field (multiple select, checkbox list, …) or a multiple upload
     * validates each value under `key.*`; without a
     * label there, an element error names the raw `key.0` instead of the field.
     *
     * @param  array<string, string>  $attributes
     * @return array<string, string>
     */
    private static function elementAttributes(Field $field, array $attributes): array
    {
        if (! StaticOptionsRule::isList($field) && ! ($field instanceof Upload && $field->isMultiple())) {
            return [];
        }
        $elements = [];
        foreach ($attributes as $key => $label) {
            $elements["{$key}.*"] = $label;
        }

        return $elements;
    }

    /** @return array<string, string> */
    private static function plainAttributes(string $key, ?string $label): array
    {
        return $label === null ? [] : [$key => $label];
    }

    /** Translatable field attributes: `field.locale` => "Label (locale)". @return array<string, string> */
    private static function translatableAttributes(string $key, ?string $label): array
    {
        if ($label === null) {
            return [];
        }

        // The locale map's own key too: "must be an array" names the field.
        $attributes = [$key => $label];
        foreach (self::contentLocales() as $locale) {
            $attributes["{$key}.{$locale}"] = "{$label} ({$locale})";
        }

        return $attributes;
    }

    /** @return list<string> */
    private static function contentLocales(): array
    {
        return array_values((array) config('tbtop-admin.content_locales', ['en']));
    }

    private static function defaultContentLocale(array $locales): string
    {
        $configured = (string) config('tbtop-admin.default_content_locale', '');
        if ($configured !== '' && in_array($configured, $locales, true)) {
            return $configured;
        }

        return $locales[0] ?? 'en';
    }
}
