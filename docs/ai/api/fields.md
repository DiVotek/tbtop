<!-- GENERATED — do not edit by hand.
     Source: docblocks in packages/php/src. Regenerate with:
     cd packages/php && UPDATE_FIXTURES=1 vendor/bin/pest --filter ApiReference -->

# Fields

> Back to [the AI guide](../README.md). Prose, gotchas and worked examples live in
> the hand-written docs; this page is the exhaustive method list.

Every field builder and its wire kind. **Every field** comes first — those methods apply to all kinds; the per-kind sections list only what that kind adds.

## Every field

`Tbtop\Admin\Dsl\Fields\Field`

| Method | What it does |
|---|---|
| `allowAnyValue(bool $state = true): static` | Drop the `in` rule static options() imply, for values the list does not hold (a legacy value on old records, options narrowed per user). |
| `columnSpan(array\|int $span): static` | Grid column span: int (1-8) or a breakpoint object {sm?, md?, lg?, xl?}. |
| `columnStart(array\|int $start): static` | Grid column start: int (1-8) or a breakpoint object {sm?, md?, lg?, xl?}. |
| `confirmed(): static` | Requires a sibling "{name}_confirmation" field to match. |
| `copyable(Closure\|string\|null $copyMessage = null, Closure\|int $copyMessageDuration = 2000): static` | Renders a copy-to-clipboard button next to the value. What lands on the clipboard is whatever reached the client, which is not always the stored value: server-formatted kinds (money/date/datetime/ number) and formatUsing() bake their output into the wire, so a money column copies "12.34 USD", not the cents. Kinds the client renders (badge/boolean/icon) and form fields copy the raw value. The message defaults to the panel's "Copied" in the request's locale. |
| `default(mixed $value): static` | Seeds the form value when the record has no key for this field. An explicit key in the form's record() always wins — even record(['x' => null]) keeps the null instead of this default. An enum case, or each case in a list (multi-value fields), is stored as its string option value (->value, ->name for a pure enum), matching options(Enum::class). A Closure is resolved (and its enum cases keyed) on read. |
| `different(string $field): static` | Value must differ from another field's value. |
| `disabled(Closure\|bool $disabled = true): static` | Server-decided initial disabled state, e.g. disabled(fn () => ! $user->isAdmin()). The node still ships and its value still submits: this is a starting state, not access control — enforce permissions server-side, and use disabledIf() for state that follows the form. |
| `disabledIf(Cond\|string $condOrField, string $op = '', mixed $value = null): static` | Client-side evaluation: the field still ships on the wire and its value still submits — only the input's interactivity is disabled. Contrast with when(), which drops the node from the wire entirely. Pass a Cond, or the shorthand ($field, $op, $value). |
| `filterUsing(callable $fn): static` | Attach a server-side filter closure: fn($query, $value) => $query. Takes priority over kind-default mapping. NEVER serialized to the wire. |
| `helperText(Closure\|string $text): static` | Muted hint text rendered below the input, above any validation error. |
| `hiddenIf(Cond\|string $condOrField, string $op = '', mixed $value = null): static` | Client-side visibility: the node still ships on the wire and its value still submits with the form even while hidden. Contrast with when(), which drops the node from the wire entirely and 404s its endpoints. Pass a Cond, or the shorthand ($field, $op, $value) — e.g. hiddenIf('type', '=', 'guest'). $field resolves against the enclosing form's values; on a table row action it resolves against the row's columns instead (hiddenIf('status', '!=', 'pending')). |
| `in(array $values): static` | Value must be one of the allowed set. |
| `label(Closure\|string $label): static` | Display label rendered above the input; defaults to a humanized $name when unset. |
| `markAsRequired(bool $state = true): static` | Sets the static "required" asterisk/UI marker only, with no rule. For a field made required through some other mechanism (a composite rule, a cross-field requiredIf already covering it) that still needs the visual indicator. |
| `meta(string $key, mixed $value): static` | Sets one of the node meta keys directly: id, hidden, disabled, hiddenIf, disabledIf. Unvalidated — any other key ships and the client ignores it. For an arbitrary wire *option* use set() instead. |
| `notIn(array $values): static` | Value must NOT be one of the listed set. |
| `nullable(): static` | Value may be null/empty (skips other rules when absent). |
| `required(): static` | Marks the field required: flags it on the wire and adds a `required` validation rule. |
| `requiredIf(Cond\|string $condOrField, string $op = '', mixed $value = null): static` | Marks the field required only when the given condition holds: sets meta.requiredIf (compiled client-side into the live asterisk) and appends the equivalent server rule, derived from the Cond. Unlike required(), this does NOT set opts['required'] - the asterisk is conditional, not static. A `truthy` condition maps to required_if_accepted (true/1/on/yes) — boolean input semantics; gate on a checkbox/boolean field, not on free text. |
| `requiredWith(string ...$fields): static` | Required only when any listed field is present. |
| `requiredWithout(string ...$fields): static` | Required only when any listed field is absent. |
| `rules(array\|string $rules): static` | Appends Laravel validation rules, merged with any already collected. Pass a `regex:` rule as an array element, never inline it in a pipe-delimited string — the pattern's own `\|` would be split on and the string form throws for this reason. |
| `rulesForLocale(string $locale, array\|string $rules): static` | Rule set for one locale of a translatable field, replacing — not adding to — whatever rules() would otherwise apply there. Only the default content locale falls back to rules() when it has no override; every other locale without one just gets 'nullable'. Unlike rules(), a pipe string here is not guarded against an inline regex: pattern. |
| `same(string $field): static` | Value must equal another field's value (e.g. password match). |
| `set(string $key, mixed $value): static` | Escape hatch: writes $key directly into the serialized node options, bypassing any dedicated fluent method. Key names are NOT validated against the schema — a typo or unsupported key ships silently and only fails (if at all) on the client. Prefer a real fluent method when one exists; use this only for a wire key with no builder support yet. |
| `tooltip(Closure\|string $text): static` | Tooltip text shown in an info-icon popover next to the field label. |
| `translatable(bool $value = true): static` | Store the value as a per-locale map instead of a scalar. On a repeater, this cascades to its sub-fields rather than translating the repeater's own value (see isTranslatableField()); pair with rulesForLocale() to validate each locale independently. |
| `when(Closure\|bool $condition): static` | Server-side existence gate: false (or a closure resolving falsy) means the node is dropped before serialization — absent from the wire, and any endpoint scoped to it (action, query, data) answers 404. Not the same as hiddenIf()/disabledIf(), which ship the node and let the client hide/disable it while its value still submits. |

## Boolean (boolean)

`Tbtop\Admin\Dsl\Fields\Boolean`

No methods beyond the shared base — see [Every field](#every-field).

## Checkbox (checkbox)

`Tbtop\Admin\Dsl\Fields\Checkbox`

No methods beyond the shared base — see [Every field](#every-field).

## CheckboxList (checkboxlist)

`Tbtop\Admin\Dsl\Fields\CheckboxList`

| Method | What it does |
|---|---|
| `options(array\|string $options): static` | Set the fixed option list. Each entry is {value, label, description?, disabled?, display?} — values are string-normalized on the wire, so seed default()/query results with string values too. 'display' (image, subtitle, html) only renders on Select; other adopters (Radio, CheckboxList, ToggleButtons, InFilter) render only description/disabled. An enum class expands to {value, label, description?}: value = ->value (->name for a pure enum), label from HasLabel else the case name, description from HasDescription. An int-backed enum still ships string values, so seed record()/default() with strings. On Select, Radio, CheckboxList and ToggleButtons the list implies validation: the server accepts only these values (disabled ones included), each element for a list value, and an empty value unless a rule demands one. Not on a Select with query() or creatable(), after allowAnyValue(), nor when the field declares its own `in:` rule. |

## Colorpicker (colorpicker)

`Tbtop\Admin\Dsl\Fields\Colorpicker`

No methods beyond the shared base — see [Every field](#every-field).

## Date (date)

`Tbtop\Admin\Dsl\Fields\Date`

| Method | What it does |
|---|---|
| `maxDate(DateTimeInterface\|string $date): static` | Latest selectable day; also the last year offered by yearPicker(). |
| `minDate(DateTimeInterface\|string $date): static` | Earliest selectable day; also the first year offered by yearPicker(). |
| `yearPicker(bool $state = true): static` | Swaps the calendar caption's year label for a year dropdown. Offers only years within minDate()/maxDate() — without them, a narrow band around today. |

## Daterange (daterange)

`Tbtop\Admin\Dsl\Fields\Daterange`

| Method | What it does |
|---|---|
| `dependsOn(array\|string $fields): static` | Declare the parent field(s) whose value this field's options depend on. Their current values reach the query() closure as ['field' => value]. |
| `disabledRanges(Closure $fn): static` | Deps-driven disabled day ranges. $fn: fn(array $deps): array — a list of ['from' => ?string, 'to' => ?string] entries, ISO days (Y-m-d), both ends inclusive-disabled. A null 'from' disables every day up to and including 'to' (min-date semantics); a null 'to' disables 'from' and everything after (max-date). At least one end must be non-null. The closure runs at page assembly (deps seeded from the form record) and again per daterange-ranges request when a dependsOn() parent changes, so it must be a pure function of $deps + captured scope. Without dependsOn() the serialized ranges are final and the endpoint is never called. |
| `keepValueOnParentChange(bool $keep = true): static` | Keep the selected value when a parent changes (default: reset to empty). |
| `whenParentEmpty(string $mode): static` | Behavior while a declared parent has no value: 'disabled' (default) — field is disabled, no request fired; 'empty' — field stays enabled but shows an empty list. |

## Datetime (datetime)

`Tbtop\Admin\Dsl\Fields\Datetime`

No methods beyond the shared base — see [Every field](#every-field).

## InFilter (in)

`Tbtop\Admin\Dsl\Fields\InFilter`

| Method | What it does |
|---|---|
| `options(array\|string $options): static` | Set the fixed option list. Each entry is {value, label, description?, disabled?, display?} — values are string-normalized on the wire, so seed default()/query results with string values too. 'display' (image, subtitle, html) only renders on Select; other adopters (Radio, CheckboxList, ToggleButtons, InFilter) render only description/disabled. An enum class expands to {value, label, description?}: value = ->value (->name for a pure enum), label from HasLabel else the case name, description from HasDescription. An int-backed enum still ships string values, so seed record()/default() with strings. On Select, Radio, CheckboxList and ToggleButtons the list implies validation: the server accepts only these values (disabled ones included), each element for a list value, and an empty value unless a rule demands one. Not on a Select with query() or creatable(), after allowAnyValue(), nor when the field declares its own `in:` rule. |

## Keyvalue (keyvalue)

`Tbtop\Admin\Dsl\Fields\Keyvalue`

No methods beyond the shared base — see [Every field](#every-field).

## MediaPicker (media)

`Tbtop\Admin\Dsl\Fields\MediaPicker`

| Method | What it does |
|---|---|
| `accept(array $mimes): static` | Filter which MIME types are visible/uploadable in the picker. |
| `collapsed(bool $value = true): static` | Multiple only: start with the list folded. Implies ->collapsible(). |
| `collapsible(bool $value = true): static` | Multiple only: put the selected files under a header showing their count, first thumbnails and total size; the header folds the list. |
| `multiple(bool $value = true): static` | Allow selecting more than one item. |
| `reorderable(bool $value = true): static` | Allow drag-to-reorder when multiple is enabled. |
| `variant(Closure\|string $variant): static` | Visual variant of the picker. Applies to single-select only — ->multiple() always renders a list of file rows regardless of variant. |

## Number (number)

`Tbtop\Admin\Dsl\Fields\Number`

| Method | What it does |
|---|---|
| `between(int\|float $min, int\|float $max): static` | Value must fall within the inclusive range. |
| `inputMode(string $mode): static` | Virtual keyboard hint for touch devices, rendered as the input's `inputmode` attribute: none, text, decimal, numeric, tel, search, email or url. It only picks the keyboard; it does not validate the value — pair it with rules such as rules(['numeric']). |
| `integer(): static` | Value must be an integer. |
| `maxValue(int\|float $value): static` | Largest accepted value. |
| `minValue(int\|float $value): static` | Smallest accepted value. |
| `multipleOf(int\|float $value): static` | Value must be a multiple of the given step. |
| `numeric(): static` | Value must be numeric. |
| `placeholder(Closure\|string $text): static` | Placeholder text shown in the empty input. |
| `prefix(JsonSerializable\|string $content): static` | Content rendered before the input, inside the control (e.g. a currency symbol or icon block). A plain string becomes a TextBlock; any other JsonSerializable node is used as-is. Display nodes only — nesting a Field here throws (an affix decorates the control, it is not a second input, and its rules would never be collected). |
| `signed(bool $signed = true): static` | The field takes negative values: touch devices get a "±" button beside the input, since the iOS decimal keypad the field opens has no minus key. Desktop keyboards type the minus as usual, so nothing changes there. |
| `step(Closure\|string\|int\|float $step): static` | Granularity of each increment (structural — drives the input's step attribute). A numeric string ('0.01') ships as a number; pass 'any' to allow arbitrary precision. A Closure's result is checked when it resolves. |
| `suffix(JsonSerializable\|string $content): static` | Content rendered after the input, inside the control. Same rules as prefix() — display nodes only, a nested Field throws. |

## Otp (otp)

`Tbtop\Admin\Dsl\Fields\Otp`

| Method | What it does |
|---|---|
| `length(int $digits = 6): static` | Number of code slots. Drives the rendered slot count AND a server "digits:N" rule, so the backend enforces the shape the UI shows. |
| `pattern(string $regex): static` | Client-side accepted-character regex; defaults to digits-only. |

## Password (password)

`Tbtop\Admin\Dsl\Fields\Password`

| Method | What it does |
|---|---|
| `alpha(): static` | Letters only. |
| `alphaDash(): static` | Letters, numbers, dashes and underscores only. |
| `alphaNum(): static` | Letters and numbers only. |
| `clearable(bool $state = true): static` | Adds a Clear button to a secret() field; clearing submits `null`. Without it a `null` for this field is dropped on the server, so the stored value can only be replaced. Implies secret(). Not shown on a required() field. |
| `endsWith(string ...$values): static` | Value must end with one of the given substrings. |
| `length(int $length): static` | Exact character count. |
| `maxLength(int $length): static` | Maximum character count. |
| `minLength(int $length): static` | Minimum character count. |
| `preview(Closure $fn): static` | Server closure `fn (string $value): string` shown beside the "Set" badge, e.g. `fn ($v) => '…'.substr($v, -4)`. Only its result reaches the browser. Implies secret(). |
| `regex(string $pattern): static` | Match a PCRE pattern. Passed as an array element so the rule collector does not split on '\|' inside the pattern. |
| `secret(bool $state = true): static` | Keeps a stored value out of the browser: the record's value never ships, the form shows whether one is set with a Replace button, and a field the user leaves alone is absent from the submitted data — so `$model->update($ctx->form)` keeps the stored secret. For a top-level form field (sections and tabs included), not a repeater sub-field. |
| `startsWith(string ...$values): static` | Value must start with one of the given substrings. |

## Radio (radio)

`Tbtop\Admin\Dsl\Fields\Radio`

| Method | What it does |
|---|---|
| `boolean(): static` | Shorthand for a 2-option Yes/No radio. No-op if ->options() was already called. |
| `inline(bool $value = true): static` | Horizontal layout instead of the default stacked list. |
| `options(array\|string $options): static` | Set the fixed option list. Each entry is {value, label, description?, disabled?, display?} — values are string-normalized on the wire, so seed default()/query results with string values too. 'display' (image, subtitle, html) only renders on Select; other adopters (Radio, CheckboxList, ToggleButtons, InFilter) render only description/disabled. An enum class expands to {value, label, description?}: value = ->value (->name for a pure enum), label from HasLabel else the case name, description from HasDescription. An int-backed enum still ships string values, so seed record()/default() with strings. On Select, Radio, CheckboxList and ToggleButtons the list implies validation: the server accepts only these values (disabled ones included), each element for a list value, and an empty value unless a rule demands one. Not on a Select with query() or creatable(), after allowAnyValue(), nor when the field declares its own `in:` rule. |
| `ternary(?string $any = null, ?string $yes = null, ?string $no = null): static` | Shorthand for a 3-option Any/Yes/No radio, the three-state filter on a boolean column: "Any" has an empty value, so it never narrows the query and is selected when no value is set. Yes/No submit "1"/"0". No-op if ->options() was already called. |

## Relation (relation)

`Tbtop\Admin\Dsl\Fields\Relation`

| Method | What it does |
|---|---|
| `creatable(array $fields, ?callable $using = null): static` | Create a related record from the picker: a "+ Create" link under the field opens a mini-form, and the saved record becomes the field's value. $fields: the mini-form; each field's own rules validate it server-side. $using: fn(array $validated, array $deps): Model — omit it to fill a new instance of the query() model with the validated data and save it (each mini-form field must be in $fillable, or it throws). Required with dependsOn() or a where() in query(), a global scope's included: those constraints are not copied onto the new row, so the closure sets them; the default path refuses otherwise. |
| `dependsOn(array\|string $fields): static` | Declare the parent field(s) whose value this field's options depend on. Their current values reach the query() closure as ['field' => value]. |
| `exists(string $table, ?string $column = null): static` | Value must exist in $table.$column (defaults column to field name). |
| `ignore(string\|int $id, string $idColumn = 'id'): static` | Skip the given record when checking uniqueness (edit pages). Appends ",{id},{idColumn}" to the most recent unique rule. |
| `keepValueOnParentChange(bool $keep = true): static` | Keep the selected value when a parent changes (default: reset to empty). |
| `labelKey(string $column): static` | Column name used as the display label in the relation picker. |
| `prefix(JsonSerializable\|string $content): static` | Content rendered before the input, inside the control (e.g. a currency symbol or icon block). A plain string becomes a TextBlock; any other JsonSerializable node is used as-is. Display nodes only — nesting a Field here throws (an affix decorates the control, it is not a second input, and its rules would never be collected). |
| `query(callable $fn): static` | Server-side data closure — never serialized, re-resolved from the page tree on each request. The closure contract depends on the adopter: TableBuilder — fn(): Builder, must return a FRESH builder each call (it is invoked once for rows and once per tab for counts); Tab — fn(Builder $q): void, narrow the table builder in place; Relation — fn(array $deps): Builder, the Eloquent query to pick from, $deps holding the dependsOn() parents' current values — search text and the result cap are applied on top by the endpoint (labelKey() LIKE, searchLimit()). |
| `searchLimit(int $max): static` | Caps how many rows the search endpoint returns. Server-only — never serialized. |
| `searchable(bool $value = true): static` | Type-ahead over the relation-search endpoint; without it the field renders the resolved label only. |
| `suffix(JsonSerializable\|string $content): static` | Content rendered after the input, inside the control. Same rules as prefix() — display nodes only, a nested Field throws. |
| `unique(string $table, ?string $column = null): static` | Value must be unique in $table.$column (defaults column to field name). |
| `whenParentEmpty(string $mode): static` | Behavior while a declared parent has no value: 'disabled' (default) — field is disabled, no request fired; 'empty' — field stays enabled but shows an empty list. |

## Repeater (repeater)

`Tbtop\Admin\Dsl\Fields\Repeater`

| Method | What it does |
|---|---|
| `collapsible(bool $collapsible = true): static` | Render each row collapsed to a one-line summary; click to expand the edit form. Off by default — existing repeaters stay fully expanded. |
| `defaultItems(Closure\|int $count): static` | Row count RecordDefaults pads the seeded record up to, but only when the repeater's key is absent from the record entirely — it never trims or tops up an explicitly supplied value. Rows beyond any default() content are created empty, so a repeater can ship pre-filled rows plus blank ones as a prompt. |
| `fields(array $fields): static` | Child fields making up one row. May contain another repeater to nest — validation rules prefix through every level as `x.*.child.*.field`. |
| `maxItems(Closure\|int $max): static` | Client-enforced cap on row count (disables "Add row" at the limit). Not re-checked server-side — a direct request can still submit more rows. |
| `minItems(Closure\|int $min): static` | Client-enforced floor on row count (disables row removal at the limit). Not re-checked server-side. |
| `summary(string $field): static` | Sub-field name whose value fills the collapsed row's title (e.g. 'label'). Only read when collapsible. |

## Richtext (richtext)

`Tbtop\Admin\Dsl\Fields\Richtext`

| Method | What it does |
|---|---|
| `embeds(array $embeds): static` | Block kinds the editor can insert as cards (slash menu "Blocks" group and the toolbar "Block" button). Each embed's data is validated against its fields on save, in every locale of a translatable field. |
| `images(bool $value = true): static` | Lets the editor insert pictures from the media library: the toolbar "Image" button and /image open the media picker, a dropped or pasted image file is uploaded to the library. The document stores {type: "image", version: 1, mediaId, src, alt}: mediaId is what a site renders (the item's current URL), src only the editor preview. Needs the panel's media library. |
| `maxEmbeds(int $max): static` | Server-side cap on embeds per document (at least 1); a save with more fails on the field. No limit by default. |
| `placeholder(Closure\|string $text): static` | Placeholder text shown in the empty editor. |

## Select (select)

`Tbtop\Admin\Dsl\Fields\Select`

| Method | What it does |
|---|---|
| `creatable(array $fields, callable $using): static` | Allow creating a new option on the fly. $fields: form fields shown in the creation mini-form. $using: server closure fn(array $validated, array $deps): array{value: string, label: string} Must return ['value' => ..., 'label' => ...]. $deps holds the dependsOn() parents' values, as query() gets them. |
| `dependsOn(array\|string $fields): static` | Declare the parent field(s) whose value this field's options depend on. Their current values reach the query() closure as ['field' => value]. |
| `exists(string $table, ?string $column = null): static` | Value must exist in $table.$column (defaults column to field name). |
| `ignore(string\|int $id, string $idColumn = 'id'): static` | Skip the given record when checking uniqueness (edit pages). Appends ",{id},{idColumn}" to the most recent unique rule. |
| `keepValueOnParentChange(bool $keep = true): static` | Keep the selected value when a parent changes (default: reset to empty). |
| `multiple(bool $value = true): static` | Allow selecting more than one value. |
| `options(array\|string $options): static` | Set the fixed option list. Each entry is {value, label, description?, disabled?, display?} — values are string-normalized on the wire, so seed default()/query results with string values too. 'display' (image, subtitle, html) only renders on Select; other adopters (Radio, CheckboxList, ToggleButtons, InFilter) render only description/disabled. An enum class expands to {value, label, description?}: value = ->value (->name for a pure enum), label from HasLabel else the case name, description from HasDescription. An int-backed enum still ships string values, so seed record()/default() with strings. On Select, Radio, CheckboxList and ToggleButtons the list implies validation: the server accepts only these values (disabled ones included), each element for a list value, and an empty value unless a rule demands one. Not on a Select with query() or creatable(), after allowAnyValue(), nor when the field declares its own `in:` rule. |
| `prefix(JsonSerializable\|string $content): static` | Content rendered before the input, inside the control (e.g. a currency symbol or icon block). A plain string becomes a TextBlock; any other JsonSerializable node is used as-is. Display nodes only — nesting a Field here throws (an affix decorates the control, it is not a second input, and its rules would never be collected). |
| `query(callable $fn): static` | Dynamic option source, served from the select-options endpoint. Any source works — a database, a config array, an enum, an external API. $fn: fn(array $deps, string $search): array $deps — current values of the fields named in dependsOn(), or []. $search — the user's current search text, '' when the list first opens. Return either a list of ['value' => ..., 'label' => ...] rows, or an associative value => label map (e.g. User::pluck('name', 'id')). Applying $search and capping the result count are the closure's responsibility — nothing filters or truncates on its behalf. A stored value's label is resolved from the associative map when the closure returns one and the value is present; otherwise from resolveUsing(); otherwise the raw value is displayed. |
| `resolveUsing(callable $fn): static` | Resolve a stored value back to its display label when query() cannot. $fn: fn(string $value): string\|array\|null — null when the value no longer exists. Return an option array (['label' => ..., 'display' => [...]]) to keep image/subtitle/html on a value the dropdown never listed. |
| `searchable(bool $value = true): static` | Render as a filterable combobox instead of a plain select. With static options the filtering is client-side over labels; with query() the typed term reaches the closure and filtering happens server-side. |
| `suffix(JsonSerializable\|string $content): static` | Content rendered after the input, inside the control. Same rules as prefix() — display nodes only, a nested Field throws. |
| `unique(string $table, ?string $column = null): static` | Value must be unique in $table.$column (defaults column to field name). |
| `whenParentEmpty(string $mode): static` | Behavior while a declared parent has no value: 'disabled' (default) — field is disabled, no request fired; 'empty' — field stays enabled but shows an empty list. |

## Slider (slider)

`Tbtop\Admin\Dsl\Fields\Slider`

| Method | What it does |
|---|---|
| `between(int\|float $min, int\|float $max): static` | Value must fall within the inclusive range. |
| `integer(): static` | Value must be an integer. |
| `max(Closure\|int\|float $value): static` | Highest selectable value (structural — drives the track range). |
| `maxValue(int\|float $value): static` | Largest accepted value. |
| `min(Closure\|int\|float $value): static` | Lowest selectable value (structural — drives the track range). |
| `minValue(int\|float $value): static` | Smallest accepted value. |
| `multipleOf(int\|float $value): static` | Value must be a multiple of the given step. |
| `numeric(): static` | Value must be numeric. |
| `step(Closure\|int\|float $value): static` | Granularity of each thumb move (structural — drives snapping). |

## Slug (slug)

`Tbtop\Admin\Dsl\Fields\Slug`

| Method | What it does |
|---|---|
| `alpha(): static` | Letters only. |
| `alphaDash(): static` | Letters, numbers, dashes and underscores only. |
| `alphaNum(): static` | Letters and numbers only. |
| `endsWith(string ...$values): static` | Value must end with one of the given substrings. |
| `fromField(string $fieldName): static` | Set the source field whose value is used to auto-generate the slug. A translatable source derives from the default content locale; name a locale leaf (`title.en`) to pin another. |
| `length(int $length): static` | Exact character count. |
| `maxLength(int $length): static` | Maximum character count. |
| `minLength(int $length): static` | Minimum character count. |
| `regex(string $pattern): static` | Match a PCRE pattern. Passed as an array element so the rule collector does not split on '\|' inside the pattern. |
| `startsWith(string ...$values): static` | Value must start with one of the given substrings. |

## Tags (tags)

`Tbtop\Admin\Dsl\Fields\Tags`

No methods beyond the shared base — see [Every field](#every-field).

## Text (text)

`Tbtop\Admin\Dsl\Fields\Text`

| Method | What it does |
|---|---|
| `alpha(): static` | Letters only. |
| `alphaDash(): static` | Letters, numbers, dashes and underscores only. |
| `alphaNum(): static` | Letters and numbers only. |
| `endsWith(string ...$values): static` | Value must end with one of the given substrings. |
| `exists(string $table, ?string $column = null): static` | Value must exist in $table.$column (defaults column to field name). |
| `ignore(string\|int $id, string $idColumn = 'id'): static` | Skip the given record when checking uniqueness (edit pages). Appends ",{id},{idColumn}" to the most recent unique rule. |
| `inputMode(string $mode): static` | Virtual keyboard hint for touch devices, rendered as the input's `inputmode` attribute: none, text, decimal, numeric, tel, search, email or url. It only picks the keyboard; it does not validate the value — pair it with rules such as rules(['numeric']). |
| `length(int $length): static` | Exact character count. |
| `mask(Closure\|string $pattern): static` | Static input mask, Filament token alphabet: `9` = digit, `a` = letter, `*` = alphanumeric; any other character is a literal that the client inserts automatically (e.g. '(999) 999-9999'). No support for optional or repeating tokens — it's a fixed-length pattern only. |
| `maxLength(int $length): static` | Maximum character count. |
| `minLength(int $length): static` | Minimum character count. |
| `placeholder(Closure\|array\|string $text): static` | Placeholder text shown while the field is empty. Pass a locale map (`['en' => 'Page title', 'uk' => 'Назва сторінки']`) on a translatable field to show each locale's text on its own tab; a locale missing from the map shows none. A non-translatable field reads the default content locale. A Closure may return either form; its map is checked when it resolves. |
| `prefix(JsonSerializable\|string $content): static` | Content rendered before the input, inside the control (e.g. a currency symbol or icon block). A plain string becomes a TextBlock; any other JsonSerializable node is used as-is. Display nodes only — nesting a Field here throws (an affix decorates the control, it is not a second input, and its rules would never be collected). |
| `regex(string $pattern): static` | Match a PCRE pattern. Passed as an array element so the rule collector does not split on '\|' inside the pattern. |
| `startsWith(string ...$values): static` | Value must start with one of the given substrings. |
| `suffix(JsonSerializable\|string $content): static` | Content rendered after the input, inside the control. Same rules as prefix() — display nodes only, a nested Field throws. |
| `unique(string $table, ?string $column = null): static` | Value must be unique in $table.$column (defaults column to field name). |

## Textarea (textarea)

`Tbtop\Admin\Dsl\Fields\Textarea`

| Method | What it does |
|---|---|
| `alpha(): static` | Letters only. |
| `alphaDash(): static` | Letters, numbers, dashes and underscores only. |
| `alphaNum(): static` | Letters and numbers only. |
| `endsWith(string ...$values): static` | Value must end with one of the given substrings. |
| `length(int $length): static` | Exact character count. |
| `maxLength(int $length): static` | Maximum character count. |
| `minLength(int $length): static` | Minimum character count. |
| `placeholder(Closure\|array\|string $text): static` | Placeholder text shown while the field is empty. Pass a locale map (`['en' => 'Page title', 'uk' => 'Назва сторінки']`) on a translatable field to show each locale's text on its own tab; a locale missing from the map shows none. A non-translatable field reads the default content locale. A Closure may return either form; its map is checked when it resolves. |
| `regex(string $pattern): static` | Match a PCRE pattern. Passed as an array element so the rule collector does not split on '\|' inside the pattern. |
| `startsWith(string ...$values): static` | Value must start with one of the given substrings. |

## Time (time)

`Tbtop\Admin\Dsl\Fields\Time`

| Method | What it does |
|---|---|
| `minuteStep(int $minutes): static` | Minute picker granularity, 1-60. Mutually exclusive with seconds() — combining them throws. |
| `secondStep(int $seconds): static` | Second picker granularity, 1-59. Only meaningful after seconds() — calling it first throws. |
| `seconds(): static` | Show a seconds picker alongside hours/minutes. Mutually exclusive with minuteStep() — combining them throws. Call before secondStep(). |

## ToggleButtons (togglebuttons)

`Tbtop\Admin\Dsl\Fields\ToggleButtons`

| Method | What it does |
|---|---|
| `multiple(bool $value = true): static` | Allow selecting more than one value. |
| `options(array\|string $options): static` | Set the fixed option list. Each entry is {value, label, description?, disabled?, display?} — values are string-normalized on the wire, so seed default()/query results with string values too. 'display' (image, subtitle, html) only renders on Select; other adopters (Radio, CheckboxList, ToggleButtons, InFilter) render only description/disabled. An enum class expands to {value, label, description?}: value = ->value (->name for a pure enum), label from HasLabel else the case name, description from HasDescription. An int-backed enum still ships string values, so seed record()/default() with strings. On Select, Radio, CheckboxList and ToggleButtons the list implies validation: the server accepts only these values (disabled ones included), each element for a list value, and an empty value unless a rule demands one. Not on a Select with query() or creatable(), after allowAnyValue(), nor when the field declares its own `in:` rule. |

## Upload (upload)

`Tbtop\Admin\Dsl\Fields\Upload`

| Method | What it does |
|---|---|
| `accept(array\|string $accept): static` | Accepted MIME types / extensions, e.g. 'image/*', '.pdf', or a list ['application/pdf', 'image/*'] to allow several. A list is joined with commas: the wire grammar types `accept` as a string, and the client passes it straight to the DOM attribute. |
| `convertTo(Closure\|string $format): static` | Convert the stored image to this format ('webp'\|'jpeg'\|'png'). |
| `crop(?string $aspect = null): static` | Open a crop dialog before an image uploads, locked to one aspect ratio ('16:9', '1:1') or free when omitted. The browser crops and uploads the result; the original is not kept. Client-side only: enforce a ratio server-side with Laravel's `dimensions:ratio=` rule. |
| `cropAspects(array $aspects): static` | Crop with a choice of aspect ratios in the dialog, the first preselected. Each entry is 'W:H' or 'free'. |
| `cropCircle(bool $value = true): static` | Round crop mask (avatars); the stored file stays rectangular. Defaults the aspect to '1:1'. |
| `directory(string $dir): static` | Subdirectory the file is stored under (default 'uploads'). |
| `disk(string $disk): static` | Laravel filesystem disk name (default 'public'). |
| `maxFiles(int $max): static` | Maximum number of files when multiple is enabled. Not Closure-resolvable: RuleWalker turns it into the server-side `max:` rule, so it stays a literal. |
| `maxSize(int $bytes): static` | Max upload size in bytes (default 5 MiB). |
| `multiple(bool $value = true): static` | Allow selecting more than one value. |
| `quality(Closure\|int $q): static` | Encoder quality (1-100) for the converted image. |
| `reorderable(bool $value = true): static` | Allow drag-to-reorder when multiple is enabled. |
| `saveUsing(Closure $fn): static` | Override how an uploaded file is stored. The closure receives the UploadedFile and the resolved UploadFieldConfig and must return the wire shape `{path, url}`. Default stores to the configured disk. Never serialized to the client. Bypasses UploadStorer::store() entirely, so SVG sanitization is skipped — the mime-guard (accept + text/html rejection) still runs first, but a custom closure that stores SVGs must sanitize them itself. |
| `visibility(string $v): static` | Storage visibility: 'public' (default) or 'private'. |

## Embed (richtext embeds)

`Tbtop\Admin\Dsl\Fields\Embed`

| Method | What it does |
|---|---|
| `fields(array $fields): static` | The modal form's fields; the embed's `data` is exactly what they return. ->translatable() on them is ignored (a document is already per-locale), and a richtext with its own embeds() is rejected — embeds do not nest. |
| `icon(string $icon): static` | Icon shown on the card and in the insert menus (same icon names as elsewhere in the admin). |
| `label(string $label): static` | Name shown on the card, in the slash menu, the "Block" dropdown and as the modal title; defaults to the kind. |
| `summary(string $field): static` | Name of the field whose value is the card's one-line summary. A value that is not a non-empty string falls back to the label. |
