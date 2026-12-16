<!-- GENERATED — do not edit by hand.
     Source: docblocks in packages/php/src. Regenerate with:
     cd packages/php && UPDATE_FIXTURES=1 vendor/bin/pest --filter ApiReference -->

# Tables

> Back to [the AI guide](../README.md). Prose, gotchas and worked examples live in
> the hand-written docs; this page is the exhaustive method list.

The table builder, its columns, column summaries, and filter tabs.

## TableBuilder

`Tbtop\Admin\Dsl\TableBuilder`

| Method | What it does |
|---|---|
| `bulkActions(array $actions): self` | Actions available for a selection of rows, shown once at least one row is checked. |
| `columnToggle(bool $value = true): self` | Show/hide just the column-visibility ("Columns") dropdown in the toolbar. |
| `columns(array $columns): self` | Accept Column instances, raw arrays, or shorthand ['name' => 'Label']. A dotted name (Column::make('customer.name')) reads through a loaded relation via data_get — eager-load it in query() (fn () => Order::query()->with('customer')). Display only: sort and search run as SQL on the column name, so sortable()/searchable() on a dotted column errors at query time. |
| `defaultSort(string $field, string $dir = 'asc'): self` | Initial sort applied when the request carries no sort param. Feeds two couplings: groups($column) requires defaultSort($column, ...) to be set first (else it throws), and reorderable() writes its own defaultSort for the reorder column unless one is already set — so call defaultSort() before reorderable() only if you want to override it. |
| `deferFilters(bool $value = true): self` | Require an explicit Apply action before filter changes narrow the query. |
| `embedded(bool $value = true): self` | Render the table without its toolbar (search/filters/column-visibility) or pagination footer — for embedding inside a section/card alongside other content. Rows, badges, recordUrl, and perPage still apply. |
| `emptyState(string $heading, ?string $description = null, ?string $icon = null): self` | Customize the empty-table message. $icon is a registered client icon name. |
| `filters(array $fields): self` | Declare filter fields (same Field instances used in forms); renders in a modal unless filtersIn() says otherwise. Kinds with a built-in WHERE mapping: select/radio/number/date/datetime/time (=), boolean, in/tags (IN), daterange (between). Any other kind — text, relation, … — throws at request time unless it carries a filterUsing() closure. |
| `filtersCollapsed(bool $value = true): self` | Start the aside filters panel hidden until the toolbar button opens it. The user's own toggle then wins on later visits. Only meaningful when filtersIn('aside'). |
| `filtersFormColumns(int $columns): self` | Number of grid columns for the filters form layout (1-12). |
| `filtersFormWidth(string $width): self` | Width of the filters modal. Only meaningful when filtersIn('modal'). |
| `filtersIn(string $mode): self` | Where declared filters() render: a dismissible modal, inline in the toolbar, or an aside panel left of the table that a toolbar button shows and hides (a side sheet below the lg breakpoint). Any other mode throws — the client renders no filters for an unknown value. |
| `groups(string $column, bool $collapsible = false, bool $collapsed = false): self` | Group contiguous rows sharing $column's value under a header row. Requires defaultSort($column, ...) first. $collapsible makes the header a toggle that hides or shows its rows; $collapsed starts every group closed and implies $collapsible. |
| `headerActions(array $actions): self` | Actions rendered above the table (e.g. a Create button). |
| `openRecordUrlInNewTab(bool $newTab = true): self` | Open the record URL in a new browser tab. |
| `paginate(int $perPage = 25, array $options = [10, 25, 50, 100]): self` | Configure pagination. Pagination is always active; this method just customises the defaults. |
| `perPage(int $perPage): self` | Deprecated — sets only perPage on the pagination spec, kept for back-compat. Use paginate() for the unified pagination config. |
| `poll(int $seconds): self` | Re-fetch the table's rows every $seconds, keeping the current rows on screen with no loading overlay. The client pauses while the tab is hidden or rows are selected, so a poll never drops a pending bulk selection. The 5-second floor is enforced twice: below it this throws, and the client clamps whatever reaches it. |
| `query(callable $fn): static` | Server-side data closure — never serialized, re-resolved from the page tree on each request. The closure contract depends on the adopter: TableBuilder — fn(): Builder, must return a FRESH builder each call (it is invoked once for rows and once per tab for counts); Tab — fn(Builder $q): void, narrow the table builder in place; Relation — fn(array $deps): Builder, the Eloquent query to pick from, $deps holding the dependsOn() parents' current values — search text and the result cap are applied on top by the endpoint (labelKey() LIKE, searchLimit()). |
| `recordUrl(Closure $resolver): self` | Make each row a link. $resolver receives the row (the Eloquent model, or the stdClass for DB::table() rows) and returns a URL; the client navigates there on row click. Never serialized. |
| `reorderable(string $column = 'sort_order', ?Closure $using = null): self` | Enable drag-and-drop row reordering, persisting order to $column. The reorder column becomes the default sort so the persisted order survives a reload — an explicit defaultSort() set earlier still wins. Without $using the package writes each id's index to $column itself, as a query update in one transaction: no model events fire. Pass $using to persist the order yourself (a repository method, a cache flush): fn (list<int\|string> $ids, Builder $query) receives the ids in their new order, already checked against the table's query scope, and replaces the package's write. Return Effects to replace the default refreshTable. Never serialized. |
| `rowActions(array $actions): self` | Actions rendered per row, e.g. Edit/Delete. |
| `rowClick(string $actionName): self` | Set the row-click action: clicking a row triggers the named row action. Interpolated client-side; must match a name in rowActions(). |
| `searchInput(bool $value = true): self` | Show/hide just the search input in the toolbar. |
| `searchPlaceholder(string $text): self` | Placeholder text for the search input (defaults to a generic i18n string). |
| `searchable(array $fields): self` | Table-level global search fields, by FIELD name (not necessarily a visible column). Merges additively with any Column::searchable() — searchableFields() unions both lists, neither one overrides the other. |
| `set(string $key, mixed $value): self` | Escape hatch: writes $key directly into the serialized table node options, bypassing any dedicated fluent method. Key names are NOT validated against the schema — a typo or unsupported key ships silently. Prefer a real fluent method when one exists; use this only for a wire key with no builder support yet. |
| `simplePagination(bool $value = true): self` | Page without a total: skip the count() query and fetch perPage + 1 rows to know whether a next page exists. The footer shows previous/next, the current "Page N" and the per-page selector, with no "X–Y of Z" range or page-number list. For large tables where count() is the slow query; tab counts still run their own count per tab. |
| `softDeletes(S $s, string $model, array $options = []): self` | Soft-delete convenience layer over existing primitives: prepends active/trashed/all tabs and appends restore/forceDelete row + bulk actions. Each part opts out via $options. Everything MERGES with config already set, so call this AFTER your own tabs()/rowActions()/bulkActions(). The active tab lands first so it is the default; the global SoftDeletes scope hides trashed rows until the consumer switches tabs. |
| `tabs(array $tabs): self` | Declare predefined filter tabs. Tab names must be unique per table; the first declared tab is the default when no tab param is sent. |
| `toolbar(bool $value = true): self` | Show/hide the search input and column-visibility dropdown as a pair. Tabs and headerActions are unaffected. Filters (inline/modal) are unaffected — they render alongside the toolbar regardless. |
| `when(Closure\|bool $condition): static` | Server-side existence gate: false (or a closure resolving falsy) means the node is dropped before serialization — absent from the wire, and any endpoint scoped to it (action, query, data) answers 404. Not the same as hiddenIf()/disabledIf(), which ship the node and let the client hide/disable it while its value still submits. |

## Column

`Tbtop\Admin\Dsl\Column`

| Method | What it does |
|---|---|
| `align(string $align): static` | Horizontal alignment of the cell content and header. |
| `alt(string $alt): static` | Alt text for the image thumbnail. |
| `badge(array\|string $map): static` | Render the cell as a colored badge; sets kind = 'badge'. $map keys by the stored value: an inline map ['new' => ['label' => 'New', 'color' => Color::Info]] (both keys optional), or an enum class (HasLabel/HasColor, keyed by ->value, ->name for a pure enum; no label → the case name). A value without a label shows as stored, without a color in gray. The color-only map ['paid' => Color::Success] is deprecated (removed in 1.0). |
| `boolean(?string $trueIcon = null, ?string $falseIcon = null, Color\|string\|null $trueColor = null, Color\|string\|null $falseColor = null): static` | Kind sugar: sets kind = 'boolean' with optional icon/color overrides for true/false; the client renders the icon, no server formatting involved. |
| `circular(): static` | Circular shape. Last shape call wins. |
| `color(): static` | Render the column value as a color swatch; sets kind = 'color'. |
| `copyable(Closure\|string $copyMessage = 'Copied', Closure\|int $copyMessageDuration = 2000): static` | Renders a copy-to-clipboard button next to the value. What lands on the clipboard is whatever reached the client, which is not always the stored value: server-formatted kinds (money/date/datetime/ number) and formatUsing() bake their output into the wire, so a money column copies "12.34 USD", not the cents. Kinds the client renders (badge/boolean/icon) and form fields copy the raw value. |
| `date(?string $format = null): static` | Kind sugar: sets kind = 'date' and stores $format; formatting is applied server-side by KindFormat, not here. Defaults to 'Y-m-d'. |
| `datetime(?string $format = null): static` | Kind sugar: sets kind = 'datetime' and stores $format; formatting is applied server-side by KindFormat, not here. Defaults to 'Y-m-d H:i:s'. |
| `description(Closure\|string $description): static` | Muted secondary line under the cell's primary content. String → static description, serialized as-is. Closure → per-row resolver, run server-side in ColumnProjection and never serialized (mirrors tooltip()). |
| `emphasized(bool $value = true): static` | Style the cell text as an emphasized primary link-style label (e.g. a title column driving rowClick). |
| `export(?string $label = null, ?Closure $as = null, bool $enabled = true): static` | How the column lands in an ExportAction file. Without this call the column exports under its header with the value as shown on screen. $label renames the file's header; $as, fn(mixed $value, Model\|object $row): mixed, replaces the on-screen value (raw $value, before any formatting); $enabled: false leaves the column unticked in the export dialog — the user can still tick it. |
| `formatUsing(Closure $fn): static` | Server-side formatter, fn(mixed $value, Model\|object $row): mixed, run in ColumnProjection per row ($row is the raw row, before this column's own value is written back). Runs INSTEAD OF kind-sugar formatting (date/datetime/number/money), not in addition — set a kind for wire metadata (align, filter type) if needed, but formatUsing() alone decides the displayed value. Unsupported together with an editable column (toggle()/textInput()/numberInput()/selectColumn()): ColumnProjection skips formatting for editable cells so the inline editor gets the raw stored value, which makes formatUsing() silently never run. Serialization throws in that case — use prefix()/suffix() for a unit or decoration instead. |
| `group(array $columns): static` | Glue several leaf columns into one header and one cell (vertical stack). Children remain query fields; the parent is display-only, so sortable() and individuallySearchable() are rejected on it — put them on a child. searchable(), sortable() and translatable() on a child unfold into the query; the header sorts by the first sortable child. |
| `hidden(): static` | Excludes the column from the wire and from projection entirely — no client UI can bring it back. |
| `icon(string $name, string $position = 'left'): static` | A fixed icon shown beside every cell value (kebab-case Lucide name). For an icon that varies with the value, use iconMap() instead. |
| `iconMap(array $map): static` | Render the cell as an icon keyed by value; sets kind = 'icon'. A value with no entry in $map falls back to rendering the raw value as text. |
| `image(): static` | Render the column value as a thumbnail image; sets kind = 'image'. |
| `individuallySearchable(bool $value = true): static` | Enable a per-column search input in the table toolbar/header. |
| `kind(string $kind): static` | Raw kind string; prefer a dedicated kind method (money(), badge(), image(), ...) when one exists. |
| `label(string $label): static` | Column header text; defaults to a humanized $name when unset. |
| `lineClamp(int $lines): static` | Wrap the cell value onto at most $lines lines, ending the last one with an ellipsis. Mutually exclusive with wrap()/truncate()/noWrap() — last call wins. |
| `link(Closure $url, bool $external = false, ?string $icon = null): static` | Render the column as a link. $url receives the row (the Eloquent model, or the stdClass for DB::table() rows) and returns a URL or null (null → empty cell). Never serialized. Like every kind method, exclusive with the other kinds — the last one called wins. |
| `money(string $currency): static` | Money kind: takes the stored value in MINOR units (integer cents), divides by 100 and appends $currency — store 1999, not 19.99. Output only: for an inline-editable decimal amount use numberInput()->step('0.01')->suffix('USD'), and on forms number()->step('0.01')->prefix('$') with conversion in onSubmit. |
| `muted(bool $value = true): static` | Style the cell text small and muted — for secondary metadata columns (dates, parents, counts). |
| `noWrap(bool $value = true): static` | Prevent cell content from wrapping (single line, may overflow). Mutually exclusive with wrap()/truncate()/lineClamp() — last call wins. |
| `number(?int $decimals = null): static` | Kind sugar: sets kind = 'number' and stores $decimals; formatting (number_format) is applied server-side by KindFormat, not here. Omitting $decimals leaves the raw value unformatted. |
| `numberInput(): static` | Make the column an inline number input; sets kind = 'number' when no kind is already set. The cell ships the stored value raw (no number_format) so the editor can round-trip it; add prefix()/suffix() for a unit and step() for decimals. Incompatible with formatUsing() — throws at serialization. |
| `onSave(Closure $fn): static` | Consumer-provided save closure — REQUIRED when column is editable. |
| `options(array\|string $options): static` | Static options for an editable select column. Uses the same {value, label} normalization the Select field emits so the wire shape matches. An enum class expands to its cases (value = ->value, ->name for a pure enum; label from HasLabel, else the case name); descriptions are dropped. On a selectColumn() the list implies validation: the cell accepts only these values, and an empty one unless a rule demands it; rules() with its own `in:` rule replaces the implied one. |
| `prefix(JsonSerializable\|string $content): static` | Display node rendered before the cell value — in display mode for any kind (boolean ignores it) and inside the inline editor for text / number / select columns. A string becomes a TextBlock; a nested Field throws. |
| `rounded(): static` | Rounded-corner shape. Last shape call wins. |
| `rules(array\|string $rules): static` | Laravel validation rules applied before the save closure runs. Accepts pipe-delimited string or an array; deduplicates entries. |
| `searchable(bool $searchable = true): static` | Include this column in the table's global search. See TableBuilder::searchable() for how column- and table-level search combine. |
| `selectColumn(): static` | Make the column an inline (sync) select; sets kind = 'select' when no kind is already set. Incompatible with formatUsing() — throws at serialization. |
| `sortBy(string $field): static` | Server-only: sort by a different field than the column name when this column is sorted. $field may be a dot-path to a related column (e.g. "contact.full_name") — resolved via a correlated subquery, no JOIN. Ignored when sortUsing() is also set (sortUsing wins). Never serialized. |
| `sortUsing(Closure $fn): static` | Server-only: full control over the ORDER BY when this column is sorted. Wins over sortBy(). fn(Builder $query, string $direction): void\|Builder — $direction is already validated to 'asc'\|'desc'. Never serialized. |
| `sortable(bool $sortable = true): static` | Allow the user to sort the table by this column. |
| `square(): static` | Square shape (sharp corners). Last shape call wins. |
| `step(string\|int\|float $step): static` | Increment granularity of the inline number editor (its step attribute). Accepts a positive number, a numeric string ('0.01' — shipped as a number, must be > 0), or 'any' for arbitrary precision. Requires numberInput() to also be called — without it, editInput is set but no editable column is emitted, so step() silently has no effect; that combination throws at serialization. |
| `sticky(bool $value = true): static` | Pin the column to the left edge while the table scrolls horizontally. Sticky columns must lead the column list; the row-selection checkbox and drag handle stay pinned with them. |
| `suffix(JsonSerializable\|string $content): static` | Display node rendered after the cell value (e.g. a currency code). Same rules as prefix(). |
| `summarize(Summary ...$summaries): static` | Summaries under the column, in a footer row and at the end of each row group: Summary::sum(), avg(), min(), max(), count() over every row the table's query matches (not just the page), formatted like the cells, or Summary::using(fn ($query) => ..., label:) for a custom value or text. A second call replaces the first. |
| `textInput(): static` | Make the column an inline text input; sets kind = 'text' when no kind is already set. Incompatible with formatUsing() — throws at serialization. |
| `time(?string $format = null): static` | Kind sugar: sets kind = 'time' and stores $format; formatting is applied server-side by KindFormat, not here. Defaults to 'H:i'. |
| `toggle(): static` | Make the column an inline boolean toggle; sets kind = 'boolean'. Incompatible with formatUsing() — throws at serialization. |
| `toggleable(bool $toggleable = true, bool $hiddenByDefault = false): static` | Lets the user show/hide this column via the column-visibility dropdown. $hiddenByDefault only sets the initial state — the column still ships on the wire and the user can re-enable it. Contrast with hidden(), which excludes the column from the wire entirely and no UI can undo it. |
| `tooltip(Closure\|string $tooltip): static` | String → static tooltip, serialized as-is. Closure → per-row resolver, run server-side in ColumnProjection and never serialized (mirrors link()'s linkResolver pattern). |
| `translatable(bool $value = true): static` | Read the cell value from the record's per-locale map for the active locale, instead of a scalar. |
| `truncate(): static` | Truncate overflowing cell content with an ellipsis. Mutually exclusive with wrap()/noWrap()/lineClamp() — last call wins. |
| `uppercase(bool $value = true): static` | Style the cell text uppercase with wide tracking — for short code-like values (types, statuses). |
| `visible(Closure $closure): static` | Pass a closure returning bool; false → column excluded from wire & projection. |
| `visibleFrom(string $breakpoint): static` | Hides the column by default while the table is narrower than the breakpoint. Breakpoints are the table's own width, not the window's (Tailwind container sizes: sm 24rem, md 28rem, lg 32rem, xl 36rem). Only the default: the user can still turn the column on from the column menu, and that choice wins. |
| `width(string $width): static` | Column width as a CSS length (e.g. '120px', '10%'). |
| `wrap(): static` | Allow cell content to wrap onto multiple lines. Mutually exclusive with truncate()/noWrap()/lineClamp() — last call wins. |

## Summary

`Tbtop\Admin\Dsl\Summary`

| Method | What it does |
|---|---|
| `avg(?string $label = null): self` | Average of the column. Default label: "Average". |
| `count(?string $label = null): self` | Number of matching rows, shown as a plain integer. Default label: "Count". |
| `max(?string $label = null): self` | Largest value of the column. Default label: "Max". |
| `min(?string $label = null): self` | Smallest value of the column. Default label: "Min". |
| `sum(?string $label = null): self` | Sum of the column. Default label: "Sum". |
| `using(Closure $fn, string $label): self` | A custom summary: $fn receives a clone of the table's filtered query (Eloquent or query builder, sort removed) and returns the value to show, a number or text. In a row group the query is also narrowed to that group. |

## Tab

`Tbtop\Admin\Dsl\Tab`

| Method | What it does |
|---|---|
| `count(bool $count = true): self` | Opt into a count badge for this tab (off by default). |
| `description(Closure\|string $description): self` | Optional subtitle shown under the page title while this tab is active. |
| `icon(Closure\|string $name, Closure\|string $position = 'left'): static` | $name is a kebab-case Lucide icon name (e.g. 'circle-check') resolved against the client's icon registry; register custom names client-side via registerIcon before using them here. $position is 'left' (default) or 'right', placing the icon relative to the label. Either may be a Closure; a closure-supplied position is validated when it resolves. |
| `label(Closure\|string\|null $label): self` | Display text for the tab; falls back to the raw tab name when unset. |
| `query(callable $fn): static` | Server-side data closure — never serialized, re-resolved from the page tree on each request. The closure contract depends on the adopter: TableBuilder — fn(): Builder, must return a FRESH builder each call (it is invoked once for rows and once per tab for counts); Tab — fn(Builder $q): void, narrow the table builder in place; Relation — fn(array $deps): Builder, the Eloquent query to pick from, $deps holding the dependsOn() parents' current values — search text and the result cap are applied on top by the endpoint (labelKey() LIKE, searchLimit()). |
| `tooltip(Closure\|string $text): static` | Tooltip text shown on hover. |
