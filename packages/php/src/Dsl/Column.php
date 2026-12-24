<?php

namespace Tbtop\Admin\Dsl;

use Closure;
use InvalidArgumentException;
use JsonSerializable;
use Tbtop\Admin\Dsl\Concerns\CollectsRules;
use Tbtop\Admin\Dsl\Concerns\HasCopyable;
use Tbtop\Admin\Validation\ConstraintMap;
use UnitEnum;

/**
 * Fluent column descriptor for TableBuilder.
 *
 * One class — no per-kind hierarchy.  Kind-sugar methods (date, datetime,
 * number, money, boolean, badge, iconMap) set ->kind() and store format
 * metadata; the actual value transformation happens in ColumnProjection.
 *
 * Sparse serialization: only non-default / explicitly-set keys are emitted
 * so the client wire stays compact.
 */
final class Column implements JsonSerializable
{
    use CollectsRules;
    use HasCopyable;

    /** Table widths visibleFrom() accepts, narrowest first. */
    public const BREAKPOINTS = ['sm', 'md', 'lg', 'xl'];

    private ?string $label = null;

    private ?string $kind = null;

    private ?bool $sortable = null;

    /** Server-only: sortBy() target field — never serialized. */
    private ?string $sortByField = null;

    /** Server-only: sortUsing() closure — never serialized. */
    private ?Closure $sortUsingClosure = null;

    private ?bool $searchable = null;

    private ?bool $individuallySearchable = null;

    private ?bool $toggleable = null;

    /** Narrowest table width that shows the column by default; null = always shown. */
    private ?string $visibleFrom = null;

    private bool $hiddenByDefault = false;

    private ?string $align = null;

    /** @var array{name: string, position: string}|null */
    private ?array $icon = null;

    private ?string $width = null;

    private bool $sticky = false;

    /** null = not set, true = wrap, false = truncate */
    private ?bool $wrap = null;

    private ?bool $noWrap = null;

    /** Max visible lines of the cell value; null = no clamp. */
    private ?int $lineClamp = null;

    private ?string $tooltip = null;

    /** Server-only: per-row tooltip resolver — never serialized. Receives the row, returns a scalar or null. */
    private ?Closure $tooltipResolver = null;

    private ?string $description = null;

    /** Server-only: per-row description resolver — never serialized. Receives the row, returns a scalar or null. */
    private ?Closure $descriptionResolver = null;

    /** Renders the cell text as an emphasized primary-colored link-style label. */
    private ?bool $emphasized = null;

    /** Renders the cell text small and muted (secondary metadata columns). */
    private ?bool $muted = null;

    /** Renders the cell text uppercase with wide tracking. */
    private ?bool $uppercase = null;

    private ?bool $translatable = null;

    private ?Closure $formatUsing = null;

    /** Server-only: url resolver for the 'link' kind — never serialized. Receives the row, returns a URL or null. */
    private ?Closure $linkResolver = null;

    /** Extra kind-specific payload (badge, boolean, iconMap, format, decimals, currency…). */
    /** @var array<string, mixed> */
    private array $kindMeta = [];

    /** Nested leaf columns when kind is group. */
    /** @var list<Column> */
    private array $groupColumns = [];

    /** @var array<string, JsonSerializable> Display nodes rendered around the value (prefix/suffix), in display and edit mode alike. */
    private array $affixes = [];

    /**
     * Server-only: true = always hidden (never serialized / never projected).
     * Null = use $visibleClosure result (default visible).
     */
    private bool $alwaysHidden = false;

    private ?Closure $visibleClosure = null;

    // -------------------------------------------------------------------------
    // Editable-column state (server-side; onSaveClosure never serialized)
    // -------------------------------------------------------------------------

    /** 'boolean' | 'text' | 'select' | 'number' | null */
    private ?string $editAs = null;

    /** @var array{step?: int|float|string} Editor attributes, serialized as editable.input. */
    private array $editInput = [];

    /** @var list<array{value: string, label?: string}> Static options for an editable select column. */
    private array $editOptions = [];

    /** @var list<string> Laravel validation rules */
    private array $editRules = [];

    /** REQUIRED when editable — consumer provides the save logic. */
    private ?Closure $onSaveClosure = null;

    // -------------------------------------------------------------------------
    // Export state (exportClosure is server-only, never serialized)
    // -------------------------------------------------------------------------

    private bool $exportDeclared = false;

    private ?string $exportLabel = null;

    private ?Closure $exportClosure = null;

    private bool $exportEnabled = true;

    /** @var list<Summary> */
    private array $summaries = [];

    public function __construct(public readonly string $name) {}

    public static function make(string $name): static
    {
        return new self($name);
    }

    // -------------------------------------------------------------------------
    // Fluent API
    // -------------------------------------------------------------------------

    /** Column header text; defaults to a humanized $name when unset. */
    public function label(string $label): static
    {
        $this->label = $label;

        return $this;
    }

    /** Raw kind string; prefer a dedicated kind method (money(), badge(), image(), ...) when one exists. */
    public function kind(string $kind): static
    {
        $this->kind = $kind;

        return $this;
    }

    /** Allow the user to sort the table by this column. */
    public function sortable(bool $sortable = true): static
    {
        $this->sortable = $sortable;

        return $this;
    }

    /**
     * Server-only: sort by a different field than the column name when this
     * column is sorted. $field may be a dot-path to a related column (e.g.
     * "contact.full_name") — resolved via a correlated subquery, no JOIN.
     * Ignored when sortUsing() is also set (sortUsing wins). Never serialized.
     */
    public function sortBy(string $field): static
    {
        $this->sortByField = $field;

        return $this;
    }

    /**
     * Server-only: full control over the ORDER BY when this column is sorted.
     * Wins over sortBy(). fn(Builder $query, string $direction): void|Builder
     * — $direction is already validated to 'asc'|'desc'. Never serialized.
     */
    public function sortUsing(Closure $fn): static
    {
        $this->sortUsingClosure = $fn;

        return $this;
    }

    /** Server-only: the sortBy() target field, or null when not set. */
    public function sortByField(): ?string
    {
        return $this->sortByField;
    }

    /** Server-only: the sortUsing() closure, or null when not set. */
    public function sortUsingClosure(): ?Closure
    {
        return $this->sortUsingClosure;
    }

    /** Include this column in the table's global search. See TableBuilder::searchable() for how column- and table-level search combine. */
    public function searchable(bool $searchable = true): static
    {
        $this->searchable = $searchable;

        return $this;
    }

    /** Enable a per-column search input in the table toolbar/header. */
    public function individuallySearchable(bool $value = true): static
    {
        $this->individuallySearchable = $value;

        return $this;
    }

    /**
     * Lets the user show/hide this column via the column-visibility dropdown.
     * $hiddenByDefault only sets the initial state — the column still ships
     * on the wire and the user can re-enable it. Contrast with hidden(),
     * which excludes the column from the wire entirely and no UI can undo it.
     */
    public function toggleable(bool $toggleable = true, bool $hiddenByDefault = false): static
    {
        $this->toggleable = $toggleable;
        $this->hiddenByDefault = $hiddenByDefault;

        return $this;
    }

    /**
     * Hides the column by default while the table is narrower than the breakpoint.
     * Breakpoints are the table's own width, not the window's (Tailwind container
     * sizes: sm 24rem, md 28rem, lg 32rem, xl 36rem). Only the default: the user
     * can still turn the column on from the column menu, and that choice wins.
     *
     * @param  string  $breakpoint  One of self::BREAKPOINTS ('sm'|'md'|'lg'|'xl')
     */
    public function visibleFrom(string $breakpoint): static
    {
        if (! in_array($breakpoint, self::BREAKPOINTS, true)) {
            throw new InvalidArgumentException("Column [{$this->name}]: visibleFrom() takes sm, md, lg or xl, got [{$breakpoint}].");
        }
        $this->visibleFrom = $breakpoint;

        return $this;
    }

    /** Excludes the column from the wire and from projection entirely — no client UI can bring it back. */
    public function hidden(): static
    {
        $this->alwaysHidden = true;

        return $this;
    }

    /**
     * Pass a closure returning bool; false → column excluded from wire & projection.
     */
    public function visible(Closure $closure): static
    {
        $this->visibleClosure = $closure;

        return $this;
    }

    /** Horizontal alignment of the cell content and header. @param  'left'|'center'|'right'  $align */
    public function align(string $align): static
    {
        $this->align = $align;

        return $this;
    }

    /**
     * A fixed icon shown beside every cell value (kebab-case Lucide name).
     * For an icon that varies with the value, use iconMap() instead.
     *
     * @param  'left'|'right'  $position
     */
    public function icon(string $name, string $position = 'left'): static
    {
        $this->icon = ['name' => $name, 'position' => $position];

        return $this;
    }

    /** Column width as a CSS length (e.g. '120px', '10%'). */
    public function width(string $width): static
    {
        $this->width = $width;

        return $this;
    }

    /**
     * Pin the column to the left edge while the table scrolls horizontally.
     * Sticky columns must lead the column list; the row-selection checkbox
     * and drag handle stay pinned with them.
     */
    public function sticky(bool $value = true): static
    {
        $this->sticky = $value;

        return $this;
    }

    // wrap/truncate/noWrap/lineClamp are four mutually exclusive line-break modes
    // sharing three wire keys, so each setter clears the others: the last call wins.
    /** Allow cell content to wrap onto multiple lines. Mutually exclusive with truncate()/noWrap()/lineClamp() — last call wins. */
    public function wrap(): static
    {
        $this->wrap = true;
        $this->noWrap = null;
        $this->lineClamp = null;

        return $this;
    }

    /** Truncate overflowing cell content with an ellipsis. Mutually exclusive with wrap()/noWrap()/lineClamp() — last call wins. */
    public function truncate(): static
    {
        $this->wrap = false;
        $this->noWrap = null;
        $this->lineClamp = null;

        return $this;
    }

    /** Prevent cell content from wrapping (single line, may overflow). Mutually exclusive with wrap()/truncate()/lineClamp() — last call wins. */
    public function noWrap(bool $value = true): static
    {
        $this->noWrap = $value;
        if ($value) {
            $this->wrap = null;
            $this->lineClamp = null;
        }

        return $this;
    }

    /**
     * Wrap the cell value onto at most $lines lines, ending the last one with an ellipsis.
     * Mutually exclusive with wrap()/truncate()/noWrap() — last call wins.
     */
    public function lineClamp(int $lines): static
    {
        if ($lines < 1) {
            throw new InvalidArgumentException("Column [{$this->name}]: lineClamp() needs at least 1 line, got {$lines}.");
        }
        $this->lineClamp = $lines;
        $this->wrap = null;
        $this->noWrap = null;

        return $this;
    }

    /**
     * String → static tooltip, serialized as-is. Closure → per-row resolver,
     * run server-side in ColumnProjection and never serialized (mirrors
     * link()'s linkResolver pattern).
     */
    public function tooltip(string|Closure $tooltip): static
    {
        if ($tooltip instanceof Closure) {
            $this->tooltipResolver = $tooltip;

            return $this;
        }
        $this->tooltip = $tooltip;

        return $this;
    }

    /** Server-only: per-row tooltip resolver, or null when tooltip() wasn't called with a closure. */
    public function tooltipResolver(): ?Closure
    {
        return $this->tooltipResolver;
    }

    /**
     * Muted secondary line under the cell's primary content. String → static
     * description, serialized as-is. Closure → per-row resolver, run
     * server-side in ColumnProjection and never serialized (mirrors tooltip()).
     */
    public function description(string|Closure $description): static
    {
        if ($description instanceof Closure) {
            $this->descriptionResolver = $description;

            return $this;
        }
        $this->description = $description;

        return $this;
    }

    /** Server-only: per-row description resolver, or null when description() wasn't called with a closure. */
    public function descriptionResolver(): ?Closure
    {
        return $this->descriptionResolver;
    }

    /** Read the cell value from the record's per-locale map for the active locale, instead of a scalar. */
    public function translatable(bool $value = true): static
    {
        $this->translatable = $value;

        return $this;
    }

    /** Style the cell text as an emphasized primary link-style label (e.g. a title column driving rowClick). */
    public function emphasized(bool $value = true): static
    {
        $this->emphasized = $value;

        return $this;
    }

    /** Style the cell text small and muted — for secondary metadata columns (dates, parents, counts). */
    public function muted(bool $value = true): static
    {
        $this->muted = $value;

        return $this;
    }

    /** Style the cell text uppercase with wide tracking — for short code-like values (types, statuses). */
    public function uppercase(bool $value = true): static
    {
        $this->uppercase = $value;

        return $this;
    }

    /**
     * Server-side formatter, fn(mixed $value, Model|object $row): mixed, run in
     * ColumnProjection per row ($row is the raw row, before this column's own
     * value is written back). Runs INSTEAD OF kind-sugar formatting
     * (date/datetime/number/money), not in addition — set a kind for wire
     * metadata (align, filter type) if needed, but formatUsing() alone decides
     * the displayed value.
     *
     * Unsupported together with an editable column
     * (toggle()/textInput()/numberInput()/selectColumn()): ColumnProjection
     * skips formatting for editable cells so the inline editor gets the raw
     * stored value, which makes formatUsing() silently never run.
     * Serialization throws in that case — use prefix()/suffix() for a unit
     * or decoration instead.
     */
    public function formatUsing(Closure $fn): static
    {
        $this->formatUsing = $fn;

        return $this;
    }

    /**
     * How the column lands in an ExportAction file. Without this call the
     * column exports under its header with the value as shown on screen.
     * $label renames the file's header; $as, fn(mixed $value, Model|object
     * $row): mixed, replaces the on-screen value (raw $value, before any
     * formatting); $enabled: false leaves the column unticked in the export
     * dialog — the user can still tick it.
     */
    public function export(?string $label = null, ?Closure $as = null, bool $enabled = true): static
    {
        $this->exportDeclared = true;
        $this->exportLabel = $label;
        $this->exportClosure = $as;
        $this->exportEnabled = $enabled;

        return $this;
    }

    /**
     * Summaries under the column, in a footer row and at the end of each row
     * group: Summary::sum(), avg(), min(), max(), count() over every row the
     * table's query matches (not just the page), formatted like the cells, or
     * Summary::using(fn ($query) => ..., label:) for a custom value or text.
     * A second call replaces the first.
     */
    public function summarize(Summary ...$summaries): static
    {
        foreach ($summaries as $summary) {
            if (str_contains($this->name, '.') && in_array($summary->type, ['sum', 'avg', 'min', 'max'], true)) {
                throw new InvalidArgumentException(
                    "Column \"{$this->name}\": Summary::{$summary->type}() needs a column of the table's own query — use Summary::using() for a relation value.",
                );
            }
        }
        $this->summaries = array_values($summaries);

        return $this;
    }

    // -------------------------------------------------------------------------
    // Kind sugar
    // -------------------------------------------------------------------------

    /** Kind sugar: sets kind = 'date' and stores $format; formatting is applied server-side by KindFormat, not here. Defaults to 'Y-m-d'. */
    public function date(?string $format = null): static
    {
        $this->kind = 'date';
        if ($format !== null) {
            $this->kindMeta['format'] = $format;
        }

        return $this;
    }

    /** Kind sugar: sets kind = 'datetime' and stores $format; formatting is applied server-side by KindFormat, not here. Defaults to 'Y-m-d H:i:s'. */
    public function datetime(?string $format = null): static
    {
        $this->kind = 'datetime';
        if ($format !== null) {
            $this->kindMeta['format'] = $format;
        }

        return $this;
    }

    /** Kind sugar: sets kind = 'time' and stores $format; formatting is applied server-side by KindFormat, not here. Defaults to 'H:i'. */
    public function time(?string $format = null): static
    {
        $this->kind = 'time';
        if ($format !== null) {
            $this->kindMeta['format'] = $format;
        }

        return $this;
    }

    /** Kind sugar: sets kind = 'number' and stores $decimals; formatting (number_format) is applied server-side by KindFormat, not here. Omitting $decimals leaves the raw value unformatted. */
    public function number(?int $decimals = null): static
    {
        $this->kind = 'number';
        if ($decimals !== null) {
            $this->kindMeta['decimals'] = $decimals;
        }

        return $this;
    }

    /**
     * Money kind: takes the stored value in MINOR units (integer cents),
     * divides by 100 and appends $currency — store 1999, not 19.99. Output
     * only: for an inline-editable decimal amount use
     * numberInput()->step('0.01')->suffix('USD'), and on forms
     * number()->step('0.01')->prefix('$') with conversion in onSubmit.
     */
    public function money(string $currency): static
    {
        $this->kind = 'money';
        $this->kindMeta['currency'] = $currency;

        return $this;
    }

    /** Kind sugar: sets kind = 'boolean' with optional icon/color overrides for true/false; the client renders the icon, no server formatting involved. */
    public function boolean(
        ?string $trueIcon = null,
        ?string $falseIcon = null,
        Color|string|null $trueColor = null,
        Color|string|null $falseColor = null,
    ): static {
        $this->kind = 'boolean';
        $meta = KindMetaBuilder::booleanMeta($trueIcon, $falseIcon, $trueColor, $falseColor);
        if ($meta !== []) {
            $this->kindMeta['boolean'] = $meta;
        }

        return $this;
    }

    /**
     * Render the cell as a colored badge; sets kind = 'badge'. $map keys by the
     * stored value: an inline map ['new' => ['label' => 'New', 'color' =>
     * Color::Info]] (both keys optional), or an enum class (HasLabel/HasColor,
     * keyed by ->value, ->name for a pure enum; no label → the case name). A
     * value without a label shows as stored, without a color in gray. The
     * color-only map ['paid' => Color::Success] was removed in 0.10 and throws.
     *
     * @param  array<array-key, array{label?: string|null, color?: Color|string|null}|Color|string>|class-string<UnitEnum>  $map  value → descriptor (a bare color throws since 0.10), or an enum class
     */
    public function badge(array|string $map): static
    {
        $this->kind = 'badge';
        $this->kindMeta['badge'] = KindMetaBuilder::badgeMeta($map);

        return $this;
    }

    /**
     * Render the cell as an icon keyed by value; sets kind = 'icon'. A value
     * with no entry in $map falls back to rendering the raw value as text.
     *
     * @param  array<string, array{icon: string, color?: string}|string>  $map  value → ['icon', 'color'] or icon string
     */
    public function iconMap(array $map): static
    {
        $this->kind = 'icon';
        $this->kindMeta['iconMap'] = $map;

        return $this;
    }

    /** Render the column value as a thumbnail image; sets kind = 'image'. */
    public function image(): static
    {
        $this->kind = 'image';

        return $this;
    }

    /** Render the column value as a color swatch; sets kind = 'color'. */
    public function color(): static
    {
        $this->kind = 'color';

        return $this;
    }

    /**
     * Render the column as a link. $url receives the row (the Eloquent model,
     * or the stdClass for DB::table() rows) and returns a URL or null (null →
     * empty cell). Never serialized. Like every kind method, exclusive with the
     * other kinds — the last one called wins.
     */
    public function link(Closure $url, bool $external = false, ?string $icon = null): static
    {
        $this->kind = 'link';
        $this->linkResolver = $url;
        $meta = array_filter(
            ['external' => $external ? true : null, 'icon' => $icon],
            fn ($v) => $v !== null,
        );
        if ($meta !== []) {
            $this->kindMeta['link'] = $meta;
        }

        return $this;
    }

    /** Server-only: url resolver for the 'link' kind, or null when link() wasn't called. */
    public function linkResolver(): ?Closure
    {
        return $this->linkResolver;
    }

    /**
     * Glue several leaf columns into one header and one cell (vertical stack).
     * Children remain query fields; the parent is display-only, so sortable()
     * and individuallySearchable() are rejected on it — put them on a child.
     * searchable(), sortable() and translatable() on a child unfold into the
     * query; the header sorts by the first sortable child.
     *
     * @param  list<Column>  $columns
     */
    public function group(array $columns): static
    {
        $this->kind = 'group';
        $this->groupColumns = $columns;

        return $this;
    }

    /**
     * Nested leaf columns when this column is a group; empty otherwise.
     *
     * @return list<Column>
     */
    public function groupColumns(): array
    {
        return $this->groupColumns;
    }

    /** Square shape (sharp corners). Last shape call wins. */
    public function square(): static
    {
        $this->kindMeta['shape'] = 'square';

        return $this;
    }

    /** Circular shape. Last shape call wins. */
    public function circular(): static
    {
        $this->kindMeta['shape'] = 'circular';

        return $this;
    }

    /** Rounded-corner shape. Last shape call wins. */
    public function rounded(): static
    {
        $this->kindMeta['shape'] = 'rounded';

        return $this;
    }

    /** Alt text for the image thumbnail. */
    public function alt(string $alt): static
    {
        $this->kindMeta['alt'] = $alt;

        return $this;
    }

    // -------------------------------------------------------------------------
    // Editable-column fluent API
    // -------------------------------------------------------------------------

    /**
     * Make the column an inline boolean toggle; sets kind = 'boolean'.
     * Incompatible with formatUsing() — throws at serialization.
     */
    public function toggle(): static
    {
        $this->editAs = 'boolean';
        $this->kind = 'boolean';

        return $this;
    }

    /**
     * Make the column an inline text input; sets kind = 'text' when no kind
     * is already set. Incompatible with formatUsing() — throws at serialization.
     */
    public function textInput(): static
    {
        $this->editAs = 'text';
        $this->kind ??= 'text';

        return $this;
    }

    /**
     * Make the column an inline (sync) select; sets kind = 'select' when no
     * kind is already set. Incompatible with formatUsing() — throws at serialization.
     */
    public function selectColumn(): static
    {
        $this->editAs = 'select';
        $this->kind ??= 'select';

        return $this;
    }

    /**
     * Make the column an inline number input; sets kind = 'number' when no
     * kind is already set. The cell ships the stored value raw (no
     * number_format) so the editor can round-trip it; add prefix()/suffix()
     * for a unit and step() for decimals. Incompatible with formatUsing() —
     * throws at serialization.
     */
    public function numberInput(): static
    {
        $this->editAs = 'number';
        $this->kind ??= 'number';

        return $this;
    }

    /**
     * Increment granularity of the inline number editor (its step attribute).
     * Accepts a positive number, a numeric string ('0.01' — shipped as a
     * number, must be > 0), or 'any' for arbitrary precision. Requires
     * numberInput() to also be called — without it, editInput is set but no
     * editable column is emitted, so step() silently has no effect; that
     * combination throws at serialization.
     */
    public function step(int|float|string $step): static
    {
        if ($step === 'any') {
            $this->editInput['step'] = $step;

            return $this;
        }
        if (is_string($step)) {
            if (! is_numeric($step)) {
                throw new InvalidArgumentException('Column::step() only accepts a positive number, a positive numeric string, or "any".');
            }
            $step = (float) $step;
        }
        if ($step <= 0) {
            throw new InvalidArgumentException('Column::step() only accepts a positive number, a positive numeric string, or "any".');
        }
        $this->editInput['step'] = $step;

        return $this;
    }

    /**
     * Display node rendered before the cell value — in display mode for any
     * kind (boolean ignores it) and inside the inline editor for text /
     * number / select columns. A string becomes a TextBlock; a nested Field
     * throws.
     */
    public function prefix(string|JsonSerializable $content): static
    {
        return $this->setAffix('prefix', $content);
    }

    /** Display node rendered after the cell value (e.g. a currency code). Same rules as prefix(). */
    public function suffix(string|JsonSerializable $content): static
    {
        return $this->setAffix('suffix', $content);
    }

    private function setAffix(string $key, string|JsonSerializable $content): static
    {
        $node = AffixNode::normalize("Column \"{$this->name}\"", $key, $content);
        if ($node === null) {
            unset($this->affixes[$key]);
        } else {
            $this->affixes[$key] = $node;
        }

        return $this;
    }

    /**
     * Static options for an editable select column. Uses the same {value, label}
     * normalization the Select field emits so the wire shape matches. An enum
     * class expands to its cases (value = ->value, ->name for a pure enum;
     * label from HasLabel, else the case name); descriptions are dropped. On a
     * selectColumn() the list implies validation: the cell accepts only these
     * values, and an empty one unless a rule demands it; rules() with its own
     * `in:` rule replaces the implied one.
     *
     * @param  list<array{value: mixed, label: string}>|class-string<UnitEnum>  $options
     */
    public function options(array|string $options): static
    {
        $this->editOptions = is_string($options)
            ? EnumOptions::selectOptions($options)
            : OptionList::normalize($options);

        return $this;
    }

    /**
     * Laravel validation rules applied before the save closure runs.
     * Accepts pipe-delimited string or an array; deduplicates entries.
     *
     * @param  string|list<string>  $rules
     */
    public function rules(string|array $rules): static
    {
        $this->editRules = $this->appendRules($this->editRules, $rules);

        return $this;
    }

    /** Consumer-provided save closure — REQUIRED when column is editable. */
    public function onSave(Closure $fn): static
    {
        $this->onSaveClosure = $fn;

        return $this;
    }

    // -------------------------------------------------------------------------
    // Editable-column server-only accessors (never serialized)
    // -------------------------------------------------------------------------

    public function isEditable(): bool
    {
        return $this->editAs !== null;
    }

    /** Whether the column edits inline as a select (selectColumn()). */
    public function isEditableSelect(): bool
    {
        return $this->editAs === 'select';
    }

    public function isEditableNumber(): bool
    {
        return $this->editAs === 'number';
    }

    /** @return list<string> */
    public function editRuleEntries(): array
    {
        return $this->editRules;
    }

    /** @return list<array{value: string, label?: string}> The editable select's static options. */
    public function editOptionEntries(): array
    {
        return $this->editOptions;
    }

    public function labelText(): ?string
    {
        return $this->label;
    }

    public function onSaveClosure(): ?Closure
    {
        return $this->onSaveClosure;
    }

    // -------------------------------------------------------------------------
    // Server-side visibility
    // -------------------------------------------------------------------------

    /**
     * Returns true when the column should be included in the wire and projection.
     */
    public function isVisible(): bool
    {
        if ($this->alwaysHidden) {
            return false;
        }
        if ($this->visibleClosure !== null) {
            return (bool) ($this->visibleClosure)();
        }

        return true;
    }

    public function isSticky(): bool
    {
        return $this->sticky;
    }

    public function isSortable(): bool
    {
        return $this->sortable === true;
    }

    public function isSearchable(): bool
    {
        return $this->searchable === true;
    }

    public function isIndividuallySearchable(): bool
    {
        return $this->individuallySearchable === true;
    }

    public function isTranslatable(): bool
    {
        return $this->translatable === true;
    }

    public function getFormatUsing(): ?Closure
    {
        return $this->formatUsing;
    }

    /** The export(as:) override, fn(mixed $value, Model|object $row): mixed. */
    public function exportClosure(): ?Closure
    {
        return $this->exportClosure;
    }

    /** The export file's header for this column: export(label:), else the column label. */
    public function getExportLabel(): string
    {
        return $this->exportLabel ?? $this->label ?? $this->name;
    }

    /** @return list<Summary> */
    public function getSummaries(): array
    {
        return $this->summaries;
    }

    public function isExportEnabled(): bool
    {
        return $this->exportEnabled;
    }

    /** @return array<string, mixed> The kind-specific format metadata (format, decimals, currency…). */
    public function getKindMeta(): array
    {
        return $this->kindMeta;
    }

    public function getKind(): ?string
    {
        return $this->kind;
    }

    // -------------------------------------------------------------------------
    // Serialization
    // -------------------------------------------------------------------------

    /** @return array<string, mixed> */
    public function jsonSerialize(): array
    {
        $out = ['name' => $this->name, ...$this->headerWire(), ...$this->cellWire()];

        // Kind-specific metadata: format, decimals, currency, badge, boolean, iconMap
        foreach ($this->kindMeta as $key => $value) {
            $out[$key] = $value;
        }
        foreach ($this->affixes as $key => $node) {
            $out[$key] = $node;
        }

        if ($this->kind === 'group') {
            $this->assertGroupSerializable();
            $out['columns'] = array_map(
                fn (Column $child) => $child->jsonSerialize(),
                $this->groupColumns,
            );
        }

        if ($this->exportDeclared) {
            $out['export'] = $this->exportWire();
        }
        if ($this->summaries !== []) {
            $out['summaries'] = array_map(fn (Summary $s) => $s->jsonSerialize(), $this->summaries);
        }

        if ($this->editInput !== [] && $this->editAs === null) {
            throw new InvalidArgumentException(
                "Column \"{$this->name}\": step() requires numberInput().",
            );
        }

        $editable = $this->editableWire();
        if ($editable !== null) {
            $out['editable'] = $editable;
        }

        return $out;
    }

    /**
     * The header's optional keys (label, kind, sort/search/toggle), in wire
     * order; each is emitted only when set.
     *
     * @return array<string, mixed>
     */
    private function headerWire(): array
    {
        $out = [];
        if ($this->label !== null) {
            $out['label'] = $this->label;
        }
        if ($this->kind !== null) {
            $out['kind'] = $this->kind;
        }
        if ($this->sortable !== null) {
            $out['sortable'] = $this->sortable;
        }
        if ($this->searchable !== null) {
            $out['searchable'] = $this->searchable;
        }
        if ($this->individuallySearchable !== null) {
            $out['columnSearchable'] = $this->individuallySearchable;
        }
        if ($this->toggleable !== null) {
            $out['toggleable'] = $this->toggleable;
            if ($this->hiddenByDefault) {
                $out['hiddenByDefault'] = true;
            }
        }

        return $out;
    }

    /**
     * The cell's optional presentation keys, in wire order; each is emitted
     * only when set.
     *
     * @return array<string, mixed>
     */
    private function cellWire(): array
    {
        $out = [];
        if ($this->visibleFrom !== null) {
            $out['visibleFrom'] = $this->visibleFrom;
        }
        if ($this->align !== null) {
            $out['align'] = $this->align;
        }
        if ($this->icon !== null) {
            $out['icon'] = $this->icon;
        }
        if ($this->width !== null) {
            $out['width'] = $this->width;
        }
        if ($this->sticky) {
            $out['sticky'] = true;
        }
        if ($this->wrap !== null) {
            $out['wrap'] = $this->wrap;
        }
        if ($this->noWrap === true) {
            $out['noWrap'] = true;
        }
        if ($this->lineClamp !== null) {
            $out['lineClamp'] = $this->lineClamp;
        }
        if ($this->tooltip !== null) {
            $out['tooltip'] = $this->tooltip;
        }
        if ($this->description !== null) {
            $out['description'] = $this->description;
        }
        if ($this->emphasized === true) {
            $out['emphasized'] = true;
        }
        if ($this->muted === true) {
            $out['muted'] = true;
        }
        if ($this->uppercase === true) {
            $out['uppercase'] = true;
        }
        if ($this->translatable === true) {
            $out['translatable'] = true;
        }
        foreach ($this->copyableOption() as $key => $value) {
            $out[$key] = $value;
        }

        return $out;
    }

    /**
     * Editable: only emitted when editAs is set; onSaveClosure never serialized.
     *
     * @return array<string, mixed>|null
     */
    private function editableWire(): ?array
    {
        if ($this->editAs === null) {
            return null;
        }
        if ($this->formatUsing !== null) {
            throw new InvalidArgumentException(
                "Column \"{$this->name}\": formatting an inline-editable cell is unsupported, use affixes (prefix/suffix) instead.",
            );
        }
        $editable = ['as' => $this->editAs];
        $constraints = ConstraintMap::toConstraints($this->editRules);
        if ($constraints !== []) {
            $editable['constraints'] = $constraints;
        }
        if ($this->editOptions !== []) {
            $editable['options'] = $this->editOptions;
        }
        if ($this->editInput !== []) {
            $editable['input'] = $this->editInput;
        }

        return $editable;
    }

    /** @return array{label?: string, on?: false}|\stdClass An empty export() call serializes as {}. */
    private function exportWire(): array|\stdClass
    {
        $wire = [];
        if ($this->exportLabel !== null) {
            $wire['label'] = $this->exportLabel;
        }
        if (! $this->exportEnabled) {
            $wire['on'] = false;
        }

        return $wire === [] ? new \stdClass : $wire;
    }

    private function assertGroupSerializable(): void
    {
        if ($this->groupColumns === []) {
            throw new InvalidArgumentException(
                "Column \"{$this->name}\": group() requires at least one child column.",
            );
        }
        if ($this->copyableOption() !== []) {
            throw new InvalidArgumentException(
                "Column \"{$this->name}\": copyable() is not supported on a group column.",
            );
        }
        if ($this->isEditable()) {
            throw new InvalidArgumentException(
                "Column \"{$this->name}\": editable is not supported on a group column.",
            );
        }
        // A group has no value of its own — sorting or searching it would hit
        // the query by the parent name, which is not a field. Sort and search
        // belong on the children.
        if ($this->isSortable()) {
            throw new InvalidArgumentException(
                "Column \"{$this->name}\": sortable() is not supported on a group column — put it on a child.",
            );
        }
        if ($this->isIndividuallySearchable()) {
            throw new InvalidArgumentException(
                "Column \"{$this->name}\": individuallySearchable() is not supported on a group column — put it on a child.",
            );
        }
        if ($this->summaries !== []) {
            throw new InvalidArgumentException(
                "Column \"{$this->name}\": summarize() is not supported on a group column — put it on a child.",
            );
        }
        $this->assertGroupChildren();
    }

    private function assertGroupChildren(): void
    {
        foreach ($this->groupColumns as $child) {
            if ($child->getKind() === 'group' || $child->groupColumns() !== []) {
                throw new InvalidArgumentException(
                    "Column \"{$this->name}\": nested group is not supported (child \"{$child->name}\").",
                );
            }
            if ($child->isEditable()) {
                throw new InvalidArgumentException(
                    "Column \"{$child->name}\": editable is not supported inside a group.",
                );
            }
            if ($child->isIndividuallySearchable()) {
                throw new InvalidArgumentException(
                    "Column \"{$child->name}\": individuallySearchable() is not supported inside a group.",
                );
            }
        }
    }
}
