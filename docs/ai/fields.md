# Field Inventory

> Back to [./README.md](./README.md)

Check here before building any field. The inventory is **26 PHP builders** (each a
1:1 wire `kind` → client component) plus **2 client-only kinds** (`json`, `unknown`)
that have no PHP builder by design — **28 client kinds total**. The
canonical 1:1 mapping lives in [Canonical field-kind inventory](#canonical-field-kind-inventory-php--client--schema)
below; treat it as the source of truth and add to it (never fork it) when a kind lands.

**The three-part rule (from [CLAUDE.md](../../CLAUDE.md)):** adding a new field type
requires ALL three pieces in the same change: a PHP builder class in
`packages/php/src/Dsl/Fields/`, a client component registered in
`packages/client/src/`, and a schema entry in `packages/contracts/`. Two out of three
is a broken wire contract. See [./wiring.md](./wiring.md) for the contract gate.

---

## Base fluent methods (all fields)

Every field class extends `Field.php`. These methods are available on every field.

| Method | Signature | What it does |
|---|---|---|
| `label` | `label(string\|Closure $label): static` | Human-readable field label shown above the input |
| `helperText` | `helperText(string\|Closure $text): static` | Muted hint text below the input, above any error |
| `tooltip` | `tooltip(string\|Closure $text): static` | Info-icon popover text next to the label |
| `required` | `required(): static` | Marks the field required (adds `required` Laravel rule automatically) |
| `rules` | `rules(string\|array $rules): static` | Appends Laravel validation rules; pipe-string or array. **Pass regex as an array** — the pipe separator would be split |
| `rulesForLocale` | `rulesForLocale(string $locale, string\|array $rules): static` | Per-locale validation rules (for translatable fields) |
| `translatable` | `translatable(bool $value = true): static` | Marks the field as translatable; enables locale-tab UI |
| `default` | `default(mixed $value): static` | Sets the form default value (a `Closure` is resolved per request) |
| `set` | `set(string $key, mixed $value): static` | Escape hatch — writes an arbitrary option key to the wire node |
| `meta` | `meta(string $key, mixed $value): static` | Writes to the meta bag (client-side, not serialized in `opts`) |
| `filterUsing` | `filterUsing(callable $fn): static` | Server-only filter closure `fn($query, $value) => $query`; never sent to the wire |
| `when` | `when(bool\|Closure $condition): static` | Conditional **existence** (server-evaluated): a `when(false)` field never reaches the wire and its endpoints (upload, select-options/create, relation-search) return 404. Contrast `hiddenIf`, which ships the field and hides it client-side |
| `hiddenIf` | `hiddenIf(Cond\|string $condOrField, string $op = '', mixed $value = null): static` | Hides the field when a condition is met (client-evaluated) |
| `disabled` | `disabled(bool\|Closure $disabled = true): static` | Server-decided initial disabled state (`meta.disabled`). The value still submits — not access control; use `when()`/permissions for that |
| `disabledIf` | `disabledIf(Cond\|string $condOrField, string $op = '', mixed $value = null): static` | Disables the field when a condition is met (client-evaluated) |
| `columnSpan` | `columnSpan(int\|array $span): static` | Grid column span inside a `grid`/`section(columns: ...)` parent: int (1-8) or a breakpoint object `{sm?, md?, lg?, xl?}` (each 1-8) |
| `columnStart` | `columnStart(int\|array $start): static` | Grid column start offset inside a `grid`/`section(columns: ...)` parent; same int-or-breakpoint-object shape as `columnSpan` |

> **Closure option values.** Presentation setters (`label`, `helperText`, `tooltip`,
> `default`, `disabled`, `placeholder`, `mask`, `step`, `min`/`max`, `maxItems`/`minItems`/
> `defaultItems`, `convertTo`/`quality`, `variant`, `copyable`) accept a
> zero-arity `Closure` instead of a value — `->label(fn () => __('posts.title'))`,
> `->disabled(fn () => ! auth()->user()->isAdmin())`. It is resolved server-side every
> time the field is read (serialization, the validator's attribute name, record
> defaults), so keep it cheap and side-effect free; the wire carries the result, never the
> closure. A closure's result is checked when it resolves — its type (the setter's literal
> type), plus whatever the setter validates for a literal; a mismatch throws. A field dropped by `when(false)` inside a form is never
> resolved. Setters that feed a server rule (`maxFiles`, `required`, `multiple`, `disk`)
> take literals only.

> **Validation is always PHP.** The client renders zod constraints for on-blur UX
> feedback only — they are never trusted as the security boundary. All rules live in
> the PHP DSL and are enforced server-side.

---

## Fluent validation helpers

Filament-style fluent methods that wrap `rules()`. Each appends the same Laravel rule
a raw `->rules('...')` call would — they are **ergonomics, not new machinery**. Composed
per field via traits in `Dsl/Concerns/`, so a field only exposes the helpers that fit it
(a boolean has no `->minLength()`). `min`/`max` also surface as client wire constraints
(on-blur UX); the rest are server-only.

**Generic (`HasGenericRules`) — every field:**

| Method | Rule | Method | Rule |
|---|---|---|---|
| `nullable()` | `nullable` | `confirmed()` | `confirmed` |
| `same($field)` | `same:field` | `different($field)` | `different:field` |
| `requiredWith(...$f)` | `required_with:…` | `requiredWithout(...$f)` | `required_without:…` |
| `in($values)` | `in:…` | `notIn($values)` | `not_in:…` |

**String (`HasStringRules`) — text, textarea, password, slug:**

| Method | Rule | Method | Rule |
|---|---|---|---|
| `minLength($n)` | `min:n` | `maxLength($n)` | `max:n` |
| `length($n)` | `size:n` | `regex($pat)` | `regex:…` (auto array-wrapped) |
| `alpha()` | `alpha` | `alphaNum()` | `alpha_num` |
| `alphaDash()` | `alpha_dash` | `startsWith(...$v)` / `endsWith(...$v)` | `starts_with:` / `ends_with:` |

**Numeric (`HasNumericRules`) — number, slider:**

| Method | Rule | Note |
|---|---|---|
| `minValue($n)` / `maxValue($n)` | `numeric\|min:n` / `numeric\|max:n` | named `*Value` to avoid Slider's structural `min()`/`max()` |
| `between($a,$b)` | `numeric\|between:a,b` | paired with `numeric` so it reads as value range, not string length |
| `multipleOf($n)` / `integer()` / `numeric()` | `multiple_of:` / `integer` / `numeric` | |

**Database (`HasDatabaseRules`) — text, select, relation** (server-only):

```php
$s->text('email')->unique('users')                 // unique:users,email (column defaults to field name)
$s->text('email')->unique('users')->ignore($id)    // unique:users,email,{id},id  — skip the editing row
$s->relation('author_id')->exists('users', 'id')   // exists:users,id
```

> `ignore()` rewrites the last `unique` rule; call it **after** `unique()` or it throws.
> The ignore value is explicit (no auto edit-context) — pass the record's PK yourself.

See `apps/demo/app/Admin/Pages/ValidationRulesPage.php` for an end-to-end example.

---

## Field inventory

One row per field. "Field-specific methods" are those beyond the base class above.

`$s->kind('name')` is the magic `__call` shorthand; `KindClass::make('name')` is the
equivalent static factory. The only exception is `inFilter`, which is a concrete method
on `S` (not magic dispatch). `FieldKindParityTest` guards this equivalence — it checks PHP
factory ↔ PHP magic dispatch **and** that every `S::BUILT_IN_KINDS` entry is registered in
`kindMap()` (a subset check — the live map may also hold consumer kinds from `S::register`).
Despite the "parity" name it does **not** compare PHP to the client; that
mapping is the [canonical inventory](#canonical-field-kind-inventory-php--client--schema) plus
the `KitchenSinkPage`/`ContractTest` gate.

| Field | `S` factory | Wire `kind` | Field-specific methods | Needs server endpoint? |
|---|---|---|---|---|
| **Text** | `$s->text('x')` / `Text::make('x')` | `text` | `placeholder(string\|array $text)` — a locale map (`['en' => …, 'uk' => …]`) on a translatable field shows each locale's text on its tab; `mask(string $pattern)` — input mask where `9` is a digit, `a` a letter, `*` alphanumeric and anything else a literal (fixed length; no optional or repeating tokens); `prefix()`/`suffix()` for inline affixes; `inputMode(string $mode)` — mobile keyboard hint (see below) | No |
| **Textarea** | `$s->textarea('x')` / `Textarea::make('x')` | `textarea` | `placeholder(string\|array $text)` — a locale map on a translatable field, as for Text | No |
| **Password** | `$s->password('x')` / `Password::make('x')` | `password` | `secret()` — the stored value never reaches the browser; the form shows "Set" with Replace, and a field left alone is not submitted; `clearable()` adds Clear (submits `null`), `preview(Closure $fn)` shows `$fn($value)` beside "Set" — see [below](#stored-secrets--secret-on-password) | No |
| **OTP** | `$s->otp('x')` / `Otp::make('x')` | `otp` | `length(int $digits = 6)` — code slots **and** a `digits:N` rule (UI + backend agree); `pattern(string $regex)` — accepted-character regex (defaults to digits-only) | No |
| **Number** | `$s->number('x')` / `Number::make('x')` | `number` | `placeholder(string $text)`; `step(int\|float\|string $step)` — a number, a numeric string (`'0.01'`, shipped as a number) or `'any'`; first-class, no `->set()` needed; `prefix()`/`suffix()` for inline affixes; `inputMode(string $mode)` — opt-in mobile keyboard hint (see below). Value bounds are validation, not structure: use `minValue()`/`maxValue()`. There is no money input kind — for a cents column use `number()->step('0.01')->prefix('$')` and multiply by 100 in `onSubmit`; only the read side (`Column::money()`, `displayValue()->money()`) understands cents | No |
| **Date** | `$s->date('x')` / `Date::make('x')` | `date` | `yearPicker(bool $state = true)` — swaps the calendar caption's year label for a year dropdown, offering the years within the bounds below (a narrow band around today without them); `minDate(DateTimeInterface\|string $date)` / `maxDate(...)` — earliest/latest selectable day. Value is a `Y-m-d` day: `record()` cuts an ISO instant (what `$model->toArray()` gives for a date/datetime cast) or a `DateTimeInterface` to its day in the app timezone. Bind it to a date-only column; on a datetime column whose time matters use `datetime()`, since saving a day writes midnight | No |
| **Datetime** | `$s->datetime('x')` / `Datetime::make('x')` | `datetime` | none. The panel has no zone of its own: the form and datetime cells show, and the field reads, wall clocks in `app.timezone` (shared as `tbtop.timezone`), whatever zone the browser is in. The client submits the picked time as a UTC instant; on submit the server rewrites it as that instant's wall clock in `app.timezone` (`Y-m-d H:i:s`), so `$ctx->form` saves straight into a `datetime` / `immutable_datetime` cast (or a plain DATETIME column) and the form shows the picked time again. A naive `Y-m-d H:i:s` is taken as already app-local. `record()` takes the model's `toArray()` as is | No |
| **Time** | `$s->time('x')` / `Time::make('x')` | `time` | `minuteStep(int $minutes)` — `HH:MM` interval from 1 to 60 minutes; `seconds()` enables `HH:MM:SS` (combining it with `minuteStep()` throws); call `secondStep(int $seconds)` after it for a 1 to 59 second interval | No |
| **Date range** | `$s->daterange('x')` / `Daterange::make('x')` | `daterange` | `disabledRanges(Closure $fn)` — server closure `fn (array $deps): array` returning a list of `['from' => ?string, 'to' => ?string]` ISO-day ranges (both ends inclusive-disabled; a null end makes the range open, i.e. min/max-date semantics); `dependsOn(string\|array $fields)` — parent field(s) whose changes refetch the ranges. Value shape: `{from?: string, to?: string}` | Only with `disabledRanges()` + `dependsOn()` → daterange-ranges endpoint |
| **Boolean** | `$s->boolean('x')` / `Boolean::make('x')` | `boolean` | none | No |
| **Checkbox** | `$s->checkbox('x')` / `Checkbox::make('x')` | `checkbox` | none | No |
| **Radio** | `$s->radio('x')` / `Radio::make('x')` | `radio` | `options(list<{value, label, description?, disabled?}> $options)` — static option list, each option can carry its own `description` and `disabled`; `inline(bool $value = true)` — horizontal layout instead of the default stacked list; `boolean()` — shorthand for a 2-option Yes/No radio, no-op if `options()` was already called; `ternary(string $any = 'Any', string $yes = 'Yes', string $no = 'No')` — Any/Yes/No (`''`/`'1'`/`'0'`), the three-state table filter on a boolean column (Any never narrows the query), same no-op rule | No |
| **Select** | `$s->select('x')` / `Select::make('x')` | `select` | `options(array)`, `searchable(bool)`, `query(callable)` (async), `creatable(array $fields, callable $using)`, `multiple(bool)` — multi-value selection rendered as a searchable combobox with chips; when `creatable()` is set and the typed query has no exact match a "Create" row appears inline. Each option may carry `display` — either `{image?, subtitle?}` or `{html}` — see [rich options](#rich-options-image-subtitle-html) | `query()` → async-select endpoint; `creatable()` → select-create endpoint. See [./wiring.md](./wiring.md) |
| **Tags** | `$s->tags('x')` / `Tags::make('x')` | `tags` | none; multi-value string array | No |
| **Colorpicker** | `$s->colorpicker('x')` / `Colorpicker::make('x')` | `colorpicker` | none | No |
| **Key-value** | `$s->keyvalue('x')` / `Keyvalue::make('x')` | `keyvalue` | none; value shape: `Record<string, string>` | No |
| **Slug** | `$s->slug('x')` / `Slug::make('x')` | `slug` | `fromField(string $fieldName)` — source field that drives auto-generation; a translatable source uses the default content locale (`title.en` pins one). The slug follows the source while it is typed and is fixed once focus leaves the source; after that only Generate re-derives it. A saved non-empty slug starts fixed | No |
| **Upload** | `$s->upload('x')` / `Upload::make('x')` | `upload` | `accept(string\|list<string> $accept)` — MIME types/extensions e.g. `'image/*'` or `['application/pdf', 'image/*']`; `disk(string $disk)` — Laravel filesystem disk (default `'public'`) | Upload endpoint (JSON, not Inertia) — see [./wiring.md](./wiring.md) |
| **Media picker** | `$s->media('x')` / `MediaPicker::make('x')` | `media` | `multiple(bool)` — allow selecting more than one; `reorderable(bool)` — opt-in drag handles in multiple mode; the submitted ID array follows the preview order, so consumers that treat the first ID as the cover receive the chosen cover; `accept(list<string> $mimes)` — filter visible/uploadable types; `variant('inline'\|'preview')` — single-select display: 'inline' (default) is a file row (thumbnail, name, type · dimensions (images) · size, Replace and clear), 'preview' is a fully clickable preview block (dashed placeholder when empty, large image/typed file card when filled); multiple mode always renders the same rows as a list with an Add row, regardless of variant; `collapsible(bool)` / `collapsed(bool)` — multiple only: a header with the file count, first thumbnails and total size folds the list; `collapsed()` starts folded and implies collapsible | Media-library endpoint — see [./wiring.md](./wiring.md) |
| **Relation** | `$s->relation('x')` / `Relation::make('x')` | `relation` | `query(callable)` — Eloquent query builder for related records; `labelKey(string $column)` — display column (default `'name'`); `searchable(bool)`; `creatable(array $fields, ?callable $using = null)` — a `+ Create` link opens a mini-form and the saved record becomes the value, see [relation creatable](#relation-with-creatable--relation-create-endpoint) | Yes — relation-search endpoint; `creatable()` → relation-create endpoint. See [./wiring.md](./wiring.md) |
| **Repeater** | `$s->repeater('x')` / `Repeater::make('x')` | `repeater` | `fields(list<Field> $fields)` — child field list, **may contain another `repeater` to nest rows** (validation rules prefix through every level as `x.*.child.*.field`) — a `unique()` on a row field is checked per row against the table, not against the other submitted rows, so two new rows with the same value pass; `minItems(int)` / `maxItems(int)` — item bounds; `defaultItems(int)` — empty rows to seed when the value is absent; `collapsible(bool = true)` — render each row as a one-line summary that expands to its edit form on click (off by default; existing repeaters stay fully expanded); `summary(string $field)` — sub-field whose value titles the collapsed row (falls back to "Untitled"); an option field there (select, multiple select, radio, checkbox list, toggle buttons, relation) shows its picked labels joined with ", " rather than ids (a select with `query()` is looked up once for all rows, a relation once per value), and a value with no label stays its id | No |
| **Richtext** | `$s->richtext('x')` / `Richtext::make('x')` | `richtext` | Every richtext edits headings, lists, quotes, code, links, tables (`tablecell.headerState` marks a header cell), dividers (`horizontalrule`) and block alignment (the block's `format`: `left`/`center`/`right`/`justify`, `''` is the default); nothing to enable. The document reaches `onSubmit()` as posted: the host's `TrimStrings`/`ConvertEmptyStringsToNull` do not touch it (embed data is cleaned like other input). `placeholder(string $text)`; `images()` — pictures from the media library (toolbar Image, `/image`, drop or paste uploads to the library; needs the panel's media library), stored as `{type: "image", version: 1, mediaId, src, alt}` where `mediaId` is what a site renders and `src` is only the editor preview, `alt` empty = the item's own alt; a stored picture loads even where `images()` is off; `embeds(list<Embed> $embeds)` — structured blocks inside the text, see [richtext embeds](#richtext-with-embeds--embed-apply-action); `maxEmbeds(int $max)` — server-side cap | Only with `embeds()` → the reserved `__embed` action |
| **In filter** | `$s->inFilter('x')` / `Tbtop\Admin\Dsl\Fields\InFilter::make('x')` | `in` | `options(list<{value, label}> $options)` — fixed option list. **Filter context only** — use in `table()->filters()`, not in forms | No |

See the [canonical inventory](#canonical-field-kind-inventory-php--client--schema) below
for the client component each kind renders through — it is the one table kept in sync with
`registerFields.ts`.

---

### Mobile keyboard — `inputMode()` on Text and Number

A `text` field opens the letter keyboard on phones, even for prices or codes, and a `number`
field on iOS opens the full keyboard on its digits tab. `inputMode()` renders the HTML
`inputmode` attribute on the input (the masked text variant included) so the device shows the
right keyboard:

```php
$s->text('price')->inputMode('decimal')->rules(['numeric']);
$s->text('phone')->mask('(999) 999-9999')->inputMode('tel');
$s->number('quantity')->inputMode('numeric');
```

Allowed: `none`, `text`, `decimal`, `numeric`, `tel`, `search`, `email`, `url`; anything else
throws `InvalidArgumentException`. It is a keyboard hint only: it neither validates the value
nor is inferred from `rules()` or `mask()`, so set both. On `text` it is opt-in. A `number`
field defaults to `decimal`. The iOS `decimal` keypad has no minus key, so a field that takes
negative values calls `signed()`: on a touch device (`pointer: coarse`) the field gets a "±"
button that flips the sign and keeps the keypad open. Desktop keyboards type the minus as usual,
so nothing changes there.

```php
$s->number('balance_delta')->signed();
```

### Number input — decimal comma, no wheel

A `number` field renders a text input (`inputmode="decimal"`), not `type="number"`. The
native number input drops a decimal comma in an English-locale Chrome (`12,5` becomes `125`)
and steps the value when the mouse wheel turns over it. The client reads what is typed or
pasted and still sends a JSON number, or `null` for an empty field:

- either `,` or `.` is the decimal separator: `12,5` and `12.5` are both `12.5`;
- spaces and `'` group digits, and so does a separator that repeats or comes before the other
  one: `1 299,00`, `1,299,000` and `1.299,50` all read as numbers;
- a single separator is always the decimal one, so `1,299` is `1.299`, not `1299`;
- grouping must split the integer part into threes, so a typo such as `1234.599.9` holds no
  number instead of becoming a large one.

Text that holds no number is sent as typed, not as `null`, so it never clears the stored value.
The client shows "Must be a number" on blur and blocks the submit. The server refuses it too:
every number field gets the `numeric` rule (plus `nullable` unless a rule demands a value), and
so does an inline `numberInput()` column. A field that declares `numeric` itself keeps its rules
as written. Letters are refused as they are typed. On blur the field shows the canonical form
(`1 299,00` → `1299.00`). ArrowUp and ArrowDown still step by `step()`. There is no spinner.

### Stored secrets — `secret()` on Password

An API key or a token kept in an `encrypted` column must not go back to the browser, yet the
person editing the form needs to see that one is set. `secret()` does both:

```php
$s->form('settings', [
    $s->password('stripe_secret')
        ->preview(fn (string $value): string => '…'.substr($value, -4)) // optional, implies secret()
        ->clearable(),                                                   // optional, implies secret()
    $s->password('smtp_password')->secret(),
])
    ->record($settings->only(['stripe_secret', 'smtp_password'])) // decrypted by the cast
    ->onSubmit(function (ActionCtx $ctx) use ($settings) {
        $settings->update($ctx->form); // an untouched secret is absent, so it is kept
    });
```

- **Props.** `recordData()` drops the field's key, so its value is in neither the page props
  nor the HTML. The node carries only `options.secret`: `{filled: bool, clearable?: true,
  preview?: string}`. `preview()` runs on the server; only its return value ships, so the
  author decides how much of the secret to show. Without it nothing of the value is shown.
- **Form.** A stored secret renders as a masked "Set" row with **Replace** (opens an empty
  input, **Cancel** goes back) and, with `clearable()`, **Clear** (marks it "Will be cleared
  on save", **Undo** goes back). With nothing stored it is a plain input saying "Not set".
- **Submit.** A field left alone, or opened with Replace and left empty, is not sent, so
  `$ctx->form` has no key for it and `$model->update($ctx->form)` keeps the stored value. A
  replacement arrives as the new string. A clear arrives as `null`, and only on a
  `clearable()` field (a hand-made `""` counts as `null`, as empty strings become `null`
  before validation): elsewhere the server drops a `null` for the field, so an MCP agent or a
  hand-made request cannot wipe the secret by sending one.
- **Rules.** `required()` holds while a stored secret is left alone (its rules gain
  `sometimes`) and still applies to a replacement; a required secret is never clearable, even
  with `clearable()`: it shows no Clear and the server drops its `null`. With
  nothing stored, `required()` works as on any field.
- **Scope.** A top-level form field, including sections and tabs. On a repeater sub-field
  `secret()` throws when the form renders (`LogicException` in PHP, `Error` in Node) (its value would otherwise ship
  in the row). It throws the same way in a modal form loaded by `query()`, whose data is whatever the
  query returns, so keep the secret out of it. A field without `secret()` behaves as before: whatever `record()`
  holds for it ships in the props.

## Canonical field-kind inventory (PHP ↔ client ↔ schema)

This is the **source-of-truth mapping**. Every built-in field is 1:1 across all three
surfaces: one PHP builder → one wire `kind` → one client `defineFieldClient` call. There
are **zero** one-PHP-to-many-client cases — `select` is a single clean kind that branches
at runtime (static / searchable / async / creatable / multi) inside `SelectForm`, not a
family of kinds.

**Counts:** 26 PHP builders → 26 wire kinds → 26 client kinds, **plus** 2 client-only kinds
(see below) = **28 client `defineFieldClient` registrations** total.

The PHP side keeps two parallel lists that must agree: `S::BUILT_IN_KINDS` (the public
identifier list, used by test datasets) and the bootstrapped `S::kindMap()` (kind → builder
class). `FieldKindParityTest` asserts every `BUILT_IN_KINDS` entry is registered in `kindMap()`,
so a built-in present in the list but missing from the map fails CI. Add a kind → append to
**both** PHP lists (keep them in sync), the inventory table below, the
client `registerFields.ts` (which `registerBuiltins.ts` calls), and exercise it in `KitchenSinkPage` (the contract gate). Rows
are in `BUILT_IN_KINDS` order; **append new rows at the end**, do not reorder existing ones.

| # | PHP builder | `S` factory | Wire `kind` | Client kind | Client file |
|---|---|---|---|---|---|
| 1 | `Text` | `$s->text('x')` | `text` | `text` | `fields/textField.tsx` |
| 2 | `Textarea` | `$s->textarea('x')` | `textarea` | `textarea` | `fields/textareaField.tsx` |
| 3 | `Password` | `$s->password('x')` | `password` | `password` | `fields/passwordField.tsx` |
| 4 | `Otp` | `$s->otp('x')` | `otp` | `otp` | `fields/otpField.tsx` |
| 5 | `Number` | `$s->number('x')` | `number` | `number` | `fields/numberField.tsx` |
| 6 | `Date` | `$s->date('x')` | `date` | `date` | `fields/dateField.tsx` (`DateCell`; `DateForm` lives in `fields/dateForm.tsx`) |
| 7 | `Datetime` | `$s->datetime('x')` | `datetime` | `datetime` | `fields/dateField.tsx` (`DateTimeForm`/`DateTimeCell`) |
| 8 | `Boolean` | `$s->boolean('x')` | `boolean` | `boolean` | `fields/booleanField.tsx` |
| 9 | `Select` | `$s->select('x')` | `select` | `select` | `fields/selectField.tsx` (branches static/async/creatable/multi at runtime) |
| 10 | `Radio` | `$s->radio('x')` | `radio` | `radio` | `fields/radioField.tsx` |
| 11 | `Tags` | `$s->tags('x')` | `tags` | `tags` | `fields/tagsField.tsx` |
| 12 | `InFilter` | `$s->inFilter('x')` | `in` | `in` | `fields/tagsField.tsx` (reused; `TagsForm`/`TagsCell`) |
| 13 | `Checkbox` | `$s->checkbox('x')` | `checkbox` | `checkbox` | `fields/checkboxField.tsx` |
| 14 | `Colorpicker` | `$s->colorpicker('x')` | `colorpicker` | `colorpicker` | `fields/colorpickerField.tsx` |
| 15 | `Keyvalue` | `$s->keyvalue('x')` | `keyvalue` | `keyvalue` | `fields/keyvalueField.tsx` |
| 16 | `Slug` | `$s->slug('x')` | `slug` | `slug` | `fields/slugField.tsx` |
| 17 | `Upload` | `$s->upload('x')` | `upload` | `upload` | `fields/uploadField.tsx` |
| 18 | `MediaPicker` | `$s->media('x')` | `media` | `media` | `media/mediaPickerField.tsx` (outside `fields/`) |
| 19 | `Relation` | `$s->relation('x')` | `relation` | `relation` | `fields/relationField.tsx` |
| 20 | `Repeater` | `$s->repeater('x')` | `repeater` | `repeater` | `fields/repeaterField.tsx` |
| 21 | `Richtext` | `$s->richtext('x')` | `richtext` | `richtext` | `fields/richtext/` (lazy; Lexical) |
| 22 | `Daterange` | `$s->daterange('x')` | `daterange` | `daterange` | `fields/daterangeField.tsx` |
| 23 | `CheckboxList` | `$s->checkboxlist('x')` | `checkboxlist` | `checkboxlist` | `fields/checkboxListField.tsx` |
| 24 | `ToggleButtons` | `$s->togglebuttons('x')` | `togglebuttons` | `togglebuttons` | `fields/toggleButtonsField.tsx` |
| 25 | `Slider` | `$s->slider('x')` | `slider` | `slider` | `fields/sliderField.tsx` |
| 26 | `Time` | `$s->time('x')` | `time` | `time` | `fields/timeField.tsx` |
<!-- M-90 and later: append new built-in kinds below this line, in BUILT_IN_KINDS order. -->

> `inFilter` is the one factory that is a concrete method on `S`, not magic `__call`
> dispatch — but it still maps 1:1 to wire kind `in` and the client `in` registration.

### Client-only kinds (intentional asymmetry)

These two wire kinds are registered on the client (`registerFields.ts`) with **no PHP
builder** — deliberately. They are not drift to "fix" by adding a builder; a builder is a new
field type and must go through the contract gate (schema + kitchen-sink + contract test) in
its own change.

| Wire `kind` | Client file | Why no PHP builder |
|---|---|---|
| `json` | `fields/jsonField.tsx` | Escape-hatch renderer for raw JSON values. Intended to be bound per-app via `S::register('json', …)` against a consumer field class — no core builder by design. |
| `unknown` | `fields/unknownField.tsx` | Render-time fallback for any `kind` the client does not recognize. It is the safety net, never something an author selects — so it has no builder and never will. |

**Binding a client-only kind from a consumer app** (no core edit): register a PHP field class
for the kind so the DSL can author it, while the matching client renderer already exists.

```php
// In the consumer app (e.g. a service-provider boot), NOT in the package.
use Tbtop\Admin\Dsl\S;

S::register('json', \App\Admin\Fields\JsonField::class); // JsonField extends Tbtop\Admin\Dsl\Fields\Field
// Authors can then write $s->json('metadata') and the client's `json` renderer handles it.
```

`S::register($kind, $fieldClass)` requires `$fieldClass` to extend
`Tbtop\Admin\Dsl\Fields\Field`; it adds (or overrides) the entry in `kindMap()` for that
request. App-specific *client* renderers use `defineFieldClient` — see
[Custom fields](#custom-fields-app-specific).

### No closed kind enum — by design

There is **no enum of field kinds** in `structure.schema.json` or the client zod grammar:
the schema types `kind` as an open `string` (`{ "type": "string", "minLength": 1 }`), and the
zod mirror is equally open. This is intentional — `S::register` / `defineFieldClient` let a
consumer add kinds without editing the package, which a closed enum would forbid. **Do not
"tighten" the schema by enumerating kinds.** The wire contract is enforced instead by
`KitchenSinkPage` emitting a representative tree that PHP validates against the schema and the
client renders (`ContractTest`) — coverage, not enumeration.

### Reactive / cascading selects — `dependsOn()`

A `select` whose options depend on another field's value cascades via the `HasDependencies`
concern: `dependsOn(string|array $fields)` declares the parent(s), and the async `query()`
closure receives their current values as `$deps`. On a parent change the client refetches
options and clears the dependent value (opt out with `keepValueOnParentChange()`); until the
parent has a value the field is disabled, unless `whenParentEmpty('empty')` renders it
enabled with an empty option set. Daterange shares the same concern for `disabledRanges()`.
Inside a `repeater` row the parent is resolved against the **row** (`dependsOn('field')` reads
the sibling `rules.N.field`), not the root form; a root-level parent is not reachable from a row.
A plain `select` cascading from another `select` uses exactly this shape — the Relation
example below differs only in what the closure returns.

---

## Fields that need a server endpoint

Some fields call a page endpoint at runtime instead of reading only static props:
`relation` (and its `creatable()`), `select` (with `creatable()` or `query()`), `daterange` (with `disabledRanges()` +
`dependsOn()`) and `richtext` (with `embeds()`). `upload` posts to its own endpoint too — see
the [Upload field cookbook](#upload-field-cookbook).

### Relation — `relation-search` endpoint

`Relation` always requires a `query()` closure on the PHP builder. The client sends
a search string; the endpoint runs the closure, filters by the search term, and returns
matching records. The `labelKey` method sets which column is used as the display label
(defaults to `'name'`). The endpoint returns at most 50 rows: set
`tbtop-admin.relation.search_cap` to change it app-wide, or `searchLimit(int)` on one field
(server-only, never serialized).

```php
// From apps/demo/app/Admin/Pages/RelationDemoPage.php
$s->relation('author_id')->label('Author')
    ->query(fn () => User::query()->orderBy('name'))
    ->labelKey('name')
    ->searchable()
    ->rules('nullable|exists:users,id'),
```

See [./wiring.md](./wiring.md) for the endpoint request/response shape.

> The relation field ships full async type-ahead (server search endpoint + client
> combobox) as of PR #2 — the field is fully wired.

### Relation with `creatable()` — `relation-create` endpoint

`creatable(array $fields, ?callable $using = null)` adds a `+ Create` link under the
relation. It opens a dialog with the `$fields` mini-form; submitting posts to the
relation-create endpoint, which validates the payload with those fields' own rules (422
keeps the dialog open with the errors), saves the record and returns `{value, label}`.
The new record becomes the field's value and its label shows at once.

Without `$using`, the endpoint fills a new instance of the `query()` model with the
validated data and saves it with `fill()`. Only the mini-form's validated keys are written,
and the model's mass-assignment rules hold: a mini-form field that is not fillable (not in
`$fillable`, or guarded) throws a `LogicException` instead of being dropped in silence, so
add it to `$fillable` or set it in `$using`.
Only the model class is taken from `query()`: its `where()` constraints (a tenant, an
`active` flag, a global scope that adds a `where()`; `SoftDeletes` does not count) are
not applied to the new row, so a query with a `where()` needs `$using`
too — the default path throws a `LogicException` rather than save outside the scope.
Pass `$using` — `fn(array $validated, array $deps): Model` — when the new row needs more
than the form gives it. A `dependsOn()` relation requires it (the default path throws a
`LogicException`), because only the closure can set the parent key. `$deps` holds only
the declared parents and is client input, so resolve the parent through a query rather than
writing the raw key. The closure must return the created model (anything else is a
server error); its `labelKey()` column becomes the label.

```php
$s->relation('author_id')->label('Author')
    ->query(fn () => User::query()->orderBy('name'))
    ->searchable()
    ->creatable([
        $s->text('name')->label('Name')->required()->rules('max:255'),
        $s->text('email')->label('Email')->required()->rules('email|unique:users,email'),
    ]),

// Scoped by a parent: put the parent key on the new row yourself.
$s->relation('city_id')->label('City')
    ->dependsOn('country_id')
    ->query(fn (array $deps) => City::where('country_id', $deps['country_id'] ?? 0))
    ->creatable(
        [$s->text('name')->label('Name')->required()],
        function (array $data, array $deps) {
            // $deps is client input: resolve the parent through its own query.
            $country = Country::query()->find($deps['country_id'] ?? 0)
                ?? abort(422, 'Pick a country first.');

            return $country->cities()->create($data);
        },
    ),
```

### Select with `creatable()` — `select-create` endpoint

When `creatable(array $fields, callable $using)` is called, the client renders a
`+ Create` button under a **single** select, which opens a dialog holding the `$fields`
mini-form; a **multiple** select instead offers an inline create row in the combobox when
the typed query matches no option. Either way, submitting hits the select-create endpoint,
which runs the `$using` closure server-side and returns the new option's `{value, label}`.

```php
// From apps/demo/app/Admin/Pages/Concerns/PostFormFields.php
$s->select('author_id')->label('Author')
    ->searchable()
    ->creatable(
        fields: [
            $s->text('name')->label('Name')->required(),
        ],
        using: function (array $validated): array {
            $user = User::create([...]);
            return ['value' => (string) $user->id, 'label' => $user->name];
        },
    ),
```

See [./wiring.md](./wiring.md) for the endpoint shape.

### Select with `query()` — async-select endpoint

When `query(callable)` is passed instead of `options(array)`, the select fetches its
options from the server on open/search rather than reading from static props.

See [./wiring.md](./wiring.md) for the endpoint shape.

### Daterange with `disabledRanges()` + `dependsOn()` — `daterange-ranges` endpoint

`disabledRanges(Closure $fn)` computes the un-selectable day ranges server-side.
The initial ranges serialize with the page (deps seeded from the form record); when a
`dependsOn()` parent changes, the client POSTs `{deps}` to the daterange-ranges endpoint,
which re-runs the closure and answers `{ranges}`. Without `dependsOn()` the serialized
ranges are final and the endpoint is never called.

A static cutoff needs no `dependsOn()` at all:

```php
$s->daterange('sale_period')->disabledRanges(fn (array $deps) => [
    ['from' => null, 'to' => now()->subDay()->toDateString()], // nothing before today
]);
```

```php
$s->daterange('stay')->label('Stay')
    ->dependsOn('room_id')
    ->disabledRanges(fn (array $deps): array => Booking::query()
        ->where('room_id', $deps['room_id'] ?? 0)
        ->get(['starts_on', 'ends_on'])
        ->map(fn ($b) => ['from' => $b->starts_on, 'to' => $b->ends_on])
        ->all()),
```

An open end disables everything past the closed one: `['from' => null, 'to' => X]`
disables every day up to and including X; `['from' => Y, 'to' => null]` disables Y and
everything after. The client also clamps calendar navigation to the months an open
end leaves reachable.

### Richtext with `embeds()` — embed apply action

`embeds()` lets editors drop structured blocks between paragraphs, from the slash
menu ("Blocks" group) or the toolbar "Block" menu. Each block kind is an `Embed`
with an ordinary DSL field list, edited in a modal:

```php
use Tbtop\Admin\Dsl\Fields\Embed;

$s->richtext('body')->embeds([
    Embed::make('callout')->label('Callout')->icon('info')->summary('title')->fields([
        $s->text('title')->required(),
        $s->textarea('text'),
    ]),
])->maxEmbeds(10);
```

- **Stored shape (frozen):** a top-level Lexical node
  `{type: 'embed', version: 1, id, kind, data}`. `id` is a UUID assigned on insert
  and on paste; `data` holds only the declared, validated keys.
- **Modal apply** posts the modal form to the page's action endpoint under the
  reserved action name `__embed` (`payload.embed = {field, kind}`), which validates
  against the embed's fields and answers `{effects, data}`; a 422 shows inline in
  the modal.
- **Save** re-validates every embed of a declared kind (field rules, `maxEmbeds`,
  unique ids, root-level placement) and fails on the richtext key — per locale key
  for a `translatable()` richtext. Undeclared kinds pass through untouched, render
  as "Unknown block" and are dropped when pasted into a field that does not declare them.
- **Limits:** `richtext()->embeds()` inside `Embed::fields()` throws (no nesting);
  `translatable()` on an embed field is ignored — the richtext itself is the
  translated unit. Field endpoints (select options/create, relation search, upload,
  daterange ranges) resolve a field by class and name, so a `select`/`relation`/`upload`/
  `daterange` inside an embed that shares its name with one of the form (or of another
  embed) makes the form throw a `LogicException` on render — rename one of them.
- A document holding only embeds is not empty: `required()` passes.
- **Card summary:** `summary('field')` reads like a collapsed repeater row's title: an
  option field shows its picked labels (a `query()` select or a relation looks them up),
  and a blank result shows the embed's label.

---

## M-89 fields — CheckboxList, ToggleButtons, Slider

Three controls added in M-89. All three are exercised end-to-end in
`apps/demo/app/Admin/Pages/NewFeaturesPage.php` — every snippet below is copied from it.

| Field | `S` factory | Wire `kind` | Value shape | Field-specific methods |
|---|---|---|---|---|
| **CheckboxList** | `$s->checkboxlist('x')` | `checkboxlist` | **array** of selected values | `options(list<{value, label}>)` |
| **ToggleButtons** | `$s->togglebuttons('x')` | `togglebuttons` | **scalar** by default, **array** with `->multiple()` | `options(...)`, `multiple(bool $value = true)` |
| **Slider** | `$s->slider('x')` | `slider` | **number** | `min(int\|float)`, `max(int\|float)`, `step(int\|float)` — **structural track bounds**, not validation. For a value-range rule use `minValue()`/`maxValue()` (see [Fluent validation helpers](#fluent-validation-helpers)) |

**CheckboxList** — always multi-value; the form value is an array of the checked option
values:

```php
// apps/demo/app/Admin/Pages/NewFeaturesPage.php
$s->checkboxlist('channels')
    ->label('Notification channels (CheckboxList)')
    ->options([
        ['value' => 'email', 'label' => 'Email'],
        ['value' => 'sms', 'label' => 'SMS'],
        ['value' => 'push', 'label' => 'Push'],
    ])
    ->required()
    ->rules('array'),
```

**ToggleButtons** — a segmented control. **Scalar by default** (one value); call
`->multiple()` to switch it to an array value:

```php
// apps/demo/app/Admin/Pages/NewFeaturesPage.php
$s->togglebuttons('plan')                 // single → scalar value, e.g. 'pro'
    ->label('Plan (ToggleButtons, single)')
    ->options([
        ['value' => 'free', 'label' => 'Free'],
        ['value' => 'pro', 'label' => 'Pro'],
        ['value' => 'team', 'label' => 'Team'],
    ])
    ->required(),

$s->togglebuttons('tags')                 // multiple → array value, e.g. ['new']
    ->label('Tags (ToggleButtons, multiple)')
    ->multiple()
    ->options([
        ['value' => 'new', 'label' => 'New'],
        ['value' => 'sale', 'label' => 'Sale'],
        ['value' => 'hot', 'label' => 'Hot'],
    ]),
```

**Slider** — a numeric slider; `min`/`max`/`step` are first-class methods (not `->set(...)`)
because they are structural — they drive the track range and snapping:

```php
// apps/demo/app/Admin/Pages/NewFeaturesPage.php
$s->slider('volume')
    ->label('Volume (Slider)')
    ->min(0)
    ->max(100)
    ->step(5)
    ->rules('min:0|max:100'),
```

`options()` on these fields takes the same `{value, label}` list every option-driven field
uses — the values are string-normalized on the wire, so seed defaults as strings (e.g.
`->record(['plan' => 'pro', 'channels' => ['email']])`,
`NewFeaturesPage.php`). Validation is PHP as always — `rules('array')` for the
multi-value ones, numeric range rules for the slider.

### Options from an enum

Every `options()` (Select, Radio, CheckboxList, ToggleButtons, InFilter, and an editable
`Column::options()`) also takes an enum class. The cases expand to the same
`{value, label, description?}` list:

```php
enum OrderStatus: string implements HasLabel, HasDescription
{
    case Pending = 'pending';
    case Paid = 'paid';

    public function getLabel(): ?string { return __(ucfirst($this->value)); }
    public function getDescription(): ?string { return $this === self::Paid ? __('Money received') : null; }
}

$s->radio('status')->options(OrderStatus::class)->default(OrderStatus::Pending)
    ->rules(['required', Rule::enum(OrderStatus::class)]);
```

- `value` is `->value`, or `->name` for a pure enum. `label` comes from `getLabel()`; with no
  `HasLabel`, or a `null` label, it is the case name. `description` comes from
  `getDescription()` and is left out when null. `Column::options()` emits `{value, label}` only.
- The interfaces live in `Tbtop\Admin\Contracts\` (`HasLabel`, `HasColor`, `HasDescription`)
  and carry Filament 4's return types, so a Filament enum ports by swapping its `use` lines.
  An `Htmlable` label or description ships as plain text (`strip_tags`); a label that is
  `null` or empty falls back to the case name.
- `default()` accepts a case, or a list of cases for multi-value fields, and stores the
  string option values. Values passed through `record()` are not converted.
- **Int-backed enums**: option values are strings on the wire, so string-cast the form data
  (`record(['priority' => (string) $order->priority->value])`). Select, Radio, ToggleButtons
  and CheckboxList string-cast an int value themselves, but casting keeps the data consistent.
- **The option list is validated.** Static `options()` on a Select, Radio, CheckboxList or
  ToggleButtons, enum or array form, add an `in` rule over their values when the rules are
  collected: the server accepts only those values (disabled ones included). An empty value
  stays legal: `nullable` joins the rules unless one of `required`, `nullable`, `filled`,
  `present` or `accepted` is there (a `requiredIf` field hidden by its condition still sends
  null). A list value (CheckboxList, `multiple()`) gets `array` on `key` and the `in` on each
  element under `key.*`. Every list value, with static options or without (a `query()`
  multiple select, a multiple upload), gets `nullable` on the same terms: the client submits
  null for a list it emptied. A Select with `query()` or `creatable()` gets none, and neither does a
  field that declares its own `in:` rule or calls `allowAnyValue()` (for a legacy value on
  old records, or options narrowed per user). An inline `selectColumn()` gets the same rule
  from its `options()`. The rule checks the whole submitted form, so a record that still
  holds a value its field no longer lists fails every save of that form: fix the record or
  mark the field `allowAnyValue()`.

The same enum drives a badge: `Column::make('status')->badge(OrderStatus::class)` (see the
badge paragraph in [authoring-pages.md](./authoring-pages.md)).

---

## Select progression — static → searchable → async → creatable

`select` is **one wire kind** that branches at runtime by which methods you call. Pick the
rung you need; each adds capability over the one above.

**1. Static** — a fixed option list, no server round-trip. Pass `options(array)` (or
`->set('options', [...])`):

```php
// apps/demo/app/Admin/Pages/Concerns/PostFormFields.php (inside a repeater)
$s->select('type')->label('Type')
    ->set('options', [
        ['value' => 'text', 'label' => 'Text'],
        ['value' => 'link', 'label' => 'Link'],
    ]),
```

**2. Searchable** — same static options, but rendered as a filterable combobox. Add
`->searchable()`:

```php
// apps/demo/app/Admin/Pages/Concerns/PostFormFields.php
$s->select('author_id')->label('Author')
    ->searchable()
    ->set('options', $this->authorOptions())
    ->rules('nullable|exists:users,id')
```

**3. Async** — options fetched from the server on open/search instead of static props. Pass
`->query(callable)` instead of `options(array)`; this needs the async-select endpoint (see
[./wiring.md](./wiring.md)). For a pure type-ahead over a model, the dedicated `relation`
field is usually the cleaner choice:

```php
// apps/demo/app/Admin/Pages/RelationDemoPage.php
$s->relation('author_id')->label('Author')
    ->query(fn () => User::query()->orderBy('name'))
    ->labelKey('name')
    ->searchable()
    ->rules('nullable|exists:users,id'),
```

**4. Creatable** — let the user add a new option inline. Call `->creatable($fields, $using)`:
a `+ Create` button under a single select opens a dialog with the `$fields` mini-form (a
multiple select offers the create row inside the combobox instead), and submitting it runs
`$using` server-side to mint the new `{value, label}`. Needs the select-create endpoint:

```php
// apps/demo/app/Admin/Pages/Concerns/PostFormFields.php
$s->select('author_id')->label('Author')
    ->searchable()
    ->set('options', $this->authorOptions())
    ->rules('nullable|exists:users,id')
    ->creatable(
        fields: [
            $s->text('name')->label('Name')->required(),
        ],
        using: function (array $validated): array {
            $user = User::create([
                'name' => $validated['name'],
                'email' => $validated['name'].'@placeholder.local',
                'password' => '',
            ]);

            return ['value' => (string) $user->id, 'label' => $user->name ?? $user->email];
        },
    ),
```

`->multiple()` (the `HasMultiple` trait) is orthogonal to these rungs — add it to any of them
to allow more than one selection (rendered as chips).

### Rich options (image, subtitle, html)

The rungs above decide **where options come from**. `display` decides **how one looks**. It is
optional, and a plain `{value, label}` option keeps rendering exactly as before.

`display` carries `image`, `subtitle` and `html`. Set `html` and it renders alone — `image` and
`subtitle` are ignored beside it, no error:

```php
$s->select('car_id')->searchable()->options([
    [
        'value' => 12,
        'label' => 'Toyota Camry',
        'display' => [
            'image' => $car->thumbUrl,          // preview, left of the text
            'subtitle' => 'Sedan · AA1234BB',   // muted second line
        ],
    ],
    [
        'value' => 'pro',
        'label' => 'Pro — $49/mo',
        'display' => ['html' => '<b>Pro</b> <s>$99</s> $49/mo'],
    ],
]);
```

Rules worth knowing:

- **`html` wins.** Passing it alongside `image`/`subtitle` is not an error — the markup renders
  and the rest is ignored. Nothing on the wire rejects the combination.
- **`label` is always required**, including with `html`. It is the option's *text identity*:
  `searchable()` filters on it, the multi-select chip uses it for `aria-label`, and the native
  select uses it for keyboard typeahead. Text that exists only inside `html` matches none of these.
- **Everywhere means everywhere.** The dropdown, the single-select trigger and the multi chip
  all render the same option. Inline surfaces shrink the image and drop the subtitle so the
  control's height never depends on option data; `html` is capped by an `overflow-hidden` box.
- **Static and async are identical.** `query()` rows carry `display` unchanged. To keep it on a
  stored value the dropdown never listed, return an option array from `resolveUsing()`:
  ```php
  ->resolveUsing(fn (string $value): string|array|null => $value === '12'
      ? ['label' => 'Toyota Camry', 'display' => ['image' => $url]]
      : null)
  ```
- **`html` is never sanitized** — not in the field, not on the server. Compose it from trusted
  data and escape any interpolated value yourself.

Not supported: `image`/`subtitle` on `Radio`, `CheckboxList` or `ToggleButtons` — those render
`description` + `disabled` only.

---

## Upload field cookbook

The upload field's storage and image-processing config lives **inline on the field**, not in
a config profile. `apps/demo/app/Admin/Pages/UploadDemoPage.php` exercises the full surface.

| Method | Signature | Default | Purpose |
|---|---|---|---|
| `accept` | `accept(string\|list<string>)` | — | MIME types / extensions, e.g. `'image/*'`, `'.pdf'`, or a list `['application/pdf', 'image/*']` to allow several |
| `disk` | `disk(string)` | `'public'` | Laravel filesystem disk |
| `directory` | `directory(string)` | `'uploads'` | Subdirectory the file is stored under |
| `visibility` | `visibility(string)` | `'public'` | `'public'` or `'private'` |
| `maxSize` | `maxSize(int $bytes)` | 5 MiB | Max upload size in **bytes** |
| `convertTo` | `convertTo(string)` | — | Re-encode the image: `'webp'` \| `'jpeg'` \| `'png'` |
| `quality` | `quality(int)` | — | Encoder quality `1-100` for the converted image |
| `crop` | `crop(?string $aspect = null)` | — | Crop dialog before an image uploads, locked to `'W:H'` (e.g. `'16:9'`) or free when omitted |
| `cropAspects` | `cropAspects(list<string>)` | — | Crop with a choice of aspects in the dialog (`'W:H'` or `'free'`), the first preselected |
| `cropCircle` | `cropCircle(bool = true)` | `false` | Round crop mask for avatars; defaults the aspect to `'1:1'`. The stored file stays rectangular |
| `multiple` | `multiple(bool = true)` | `false` | Accept several files; the form value becomes an array of path strings |
| `maxFiles` | `maxFiles(int)` | — | Cap on file count in `multiple()` mode |
| `reorderable` | `reorderable(bool = true)` | `false` | Drag to reorder the uploaded files (`multiple()` only) |
| `saveUsing` | `saveUsing(Closure)` | — | Take over storage: receives the file plus resolved config, returns `{path, url}`. ⚠️ **Bypasses `UploadStorer`, so SVG sanitization and conversion are skipped.** The mime guard still runs first: `accept`, plus a refusal of HTML and the XML family (`text/xml`, `application/xhtml+xml`, any `+xml`) whatever `accept` allows. SVG is the one XML type it lets through, so a closure that stores SVG must sanitize it itself |

A public-disk upload that re-encodes to webp, and a private-disk one served only through the
app:

```php
// apps/demo/app/Admin/Pages/UploadDemoPage.php
// Public disk: stored under public:docs, publicly linkable.
$s->upload('doc')->label('Public document')->required()
    ->disk('public')->directory('docs')->visibility('public')
    ->accept('image/*')->maxSize(5 * 1024 * 1024)
    ->convertTo('webp')->quality(80),
// Private disk: stored on `local` (storage/app/private), served only through the app.
$s->upload('secret')->label('Private document')
    ->disk('local')->directory('private-docs')->visibility('private')
    ->accept('image/*')->maxSize(5 * 1024 * 1024)
    ->convertTo('webp')->quality(80),
```

### Cropping

`crop()` puts a crop dialog between picking an image and uploading it. The browser cuts the
selection out and uploads only the result, so `convertTo`/`quality` and media sizes apply to
the cropped image and the original is never stored (there is no re-crop later):

```php
$s->upload('cover')->accept('image/*')->crop('16:9')->convertTo('webp'),
$s->upload('avatar')->accept('image/*')->crop('1:1')->cropCircle(),
$s->upload('photo')->accept('image/*')->crop(),                     // free selection
$s->upload('hero')->accept('image/*')->cropAspects(['16:9', '4:3', 'free']),
```

- In `multiple()` mode the dialog opens for each picked image in turn; cancelling one skips
  that file, the rest still upload.
- Only JPEG, PNG and WebP open the dialog, and they keep their type. SVG, GIF, HEIC, AVIF,
  non-images and any image the browser fails to decode upload as they are.
- The aspect is a client-side guide, not validation. To enforce it, add Laravel's
  `dimensions:ratio=16/9` rule.

The upload happens over a **page-scoped JSON endpoint** (not Inertia) before the form
submits. The endpoint returns the minimal preview shape `{path, url}`; the field's form
value — what reaches `$ctx->form['file']` on submit — is the **stored path string**
(`uploads/photo.webp`), or an array of strings when `multiple()` is used. Metadata such as
`filename`, `mimeType`, `width`, `height`, and `sizes` is no longer carried through the
value; read it from disk in the submit handler if you need it (`MediaNewPage.php` shows
this). See [./wiring.md](./wiring.md) for the endpoint shape.

---

## Custom fields (app-specific)

Do not edit `packages/php/src/Dsl/Fields/` or `packages/client/src/fields/` to add an
app-specific field. Use the client registry (`registerBlock` / `defineFieldClient`) and
a matching PHP field class in the consumer app instead. See [./wiring.md](./wiring.md)
for the registration pattern; the demo's `Rating` field in
`apps/demo/resources/js/admin.tsx` is the canonical example.
