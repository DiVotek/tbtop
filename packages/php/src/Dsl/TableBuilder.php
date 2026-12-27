<?php

namespace Tbtop\Admin\Dsl;

use Closure;
use InvalidArgumentException;
use JsonSerializable;
use Tbtop\Admin\Dsl\Actions\ForceDeleteAction;
use Tbtop\Admin\Dsl\Actions\RestoreAction;
use Tbtop\Admin\Dsl\Concerns\HasServerQuery;
use Tbtop\Admin\Dsl\Concerns\HasWhen;
use Tbtop\Admin\Dsl\Fields\Field;
use Tbtop\Admin\Dsl\Fields\Select;

/**
 * Fluent table surface — DSL boundary, method count is the API.
 * The query closure stays server-side; the client fetches rows
 * from the page-scoped table endpoint.
 */
final class TableBuilder implements JsonSerializable
{
    use HasServerQuery;
    use HasWhen;

    private const FILTERS_FORM_WIDTHS = ['sm', 'md', 'lg', 'full'];

    private const FILTERS_IN_MODES = ['modal', 'inline', 'aside'];

    private const FILTERS_FORM_COLUMNS_MIN = 1;

    private const FILTERS_FORM_COLUMNS_MAX = 12;

    private const MIN_POLL_SECONDS = 5;

    /**
     * All column descriptors, including hidden ones (they need to participate
     * in projection decisions but not in wire serialization).
     *
     * @var list<Column>
     */
    private array $columnObjects = [];

    /** @var array<string, mixed> */
    private array $opts = [];

    /** @var list<string> — table-level searchable (back-compat) */
    private array $searchable = [];

    /** @var list<Field> */
    private array $filterFields = [];

    /** @var list<Tab> */
    private array $tabObjects = [];

    private ?string $filtersIn = null;

    private ?Closure $recordUrlResolver = null;

    private ?Closure $reorderClosure = null;

    /** softDeletes() row actions read `_trashed` on each row; never serialized. */
    private bool $marksTrashed = false;

    private int $paginatePerPage = 25;

    /** @var list<int> */
    private array $paginateOptions = [10, 25, 50, 100];

    private bool $simplePagination = false;

    public function __construct(public readonly string $name) {}

    /**
     * Accept Column instances, raw arrays, or shorthand ['name' => 'Label'].
     * A dotted name (Column::make('customer.name')) reads through a loaded
     * relation via data_get — eager-load it in query() (fn () =>
     * Order::query()->with('customer')). Display only: sort
     * and search run as SQL on the column name, so sortable()/searchable() on
     * a dotted column errors at query time.
     *
     * @param  array<int|string, mixed>  $columns
     */
    public function columns(array $columns): self
    {
        foreach ($columns as $key => $value) {
            if ($value instanceof Column) {
                $this->columnObjects[] = $value;
            } elseif (is_array($value)) {
                $this->columnObjects[] = self::columnFromArray($value);
            } else {
                // shorthand: 'name' => 'Label'
                $col = Column::make((string) $key)->label((string) $value)->kind('text');
                $this->columnObjects[] = $col;
            }
        }

        foreach ($this->columnObjects as $col) {
            if ($col->isEditable() && $col->onSaveClosure() === null) {
                throw new InvalidArgumentException(
                    "Editable column \"{$col->name}\" requires ->onSave() to be set."
                );
            }
        }
        $this->assertUniqueColumnNames();
        $this->assertStickyColumnsLead();

        return $this;
    }

    /**
     * Table-level global search fields, by FIELD name (not necessarily a
     * visible column). Merges additively with any Column::searchable() —
     * searchableFields() unions both lists, neither one overrides the other.
     *
     * @param  list<string>  $fields
     */
    public function searchable(array $fields): self
    {
        $this->searchable = $fields;
        $this->opts['searchable'] = $fields;

        return $this;
    }

    /**
     * Declare filter fields (same Field instances used in forms); renders in a
     * modal unless filtersIn() says otherwise. Kinds with a built-in WHERE
     * mapping: select/radio/number/date/datetime/time (=), boolean, in/tags
     * (IN), daterange (between). Any other kind — text, relation, … — throws
     * at request time unless it carries a filterUsing() closure.
     *
     * @param  list<Field>  $fields
     */
    public function filters(array $fields): self
    {
        foreach ($fields as $field) {
            if ($field instanceof Select && $field->creatableClosure() !== null) {
                throw new InvalidArgumentException(
                    "Table filter \"{$field->name}\" on table \"{$this->name}\" cannot use creatable(); select creation is only supported inside forms."
                );
            }
        }

        $this->filterFields = $fields;
        if ($this->filtersIn === null) {
            $this->filtersIn = 'modal';
        }

        return $this;
    }

    /**
     * Declare predefined filter tabs. Tab names must be unique per table;
     * the first declared tab is the default when no tab param is sent.
     *
     * @param  list<Tab>  $tabs
     */
    public function tabs(array $tabs): self
    {
        $seen = [];
        foreach ($tabs as $tab) {
            if (isset($seen[$tab->name])) {
                throw new InvalidArgumentException(
                    "Duplicate tab name \"{$tab->name}\" on table \"{$this->name}\"."
                );
            }
            $seen[$tab->name] = true;
        }
        $this->tabObjects = $tabs;

        return $this;
    }

    /** @return list<Tab> */
    public function tabObjects(): array
    {
        return $this->tabObjects;
    }

    public function findTab(string $name): ?Tab
    {
        foreach ($this->tabObjects as $tab) {
            if ($tab->name === $name) {
                return $tab;
            }
        }

        return null;
    }

    /** First declared tab — the default when the request carries no tab param. */
    public function defaultTab(): ?Tab
    {
        return $this->tabObjects[0] ?? null;
    }

    /**
     * Where declared filters() render: a dismissible modal, inline in the
     * toolbar, or an aside panel left of the table that a toolbar button
     * shows and hides (a side sheet below the lg breakpoint). Any other mode
     * throws — the client renders no filters for an unknown value.
     *
     * @param  string  $mode  One of self::FILTERS_IN_MODES ('modal'|'inline'|'aside')
     */
    public function filtersIn(string $mode): self
    {
        if (! in_array($mode, self::FILTERS_IN_MODES, true)) {
            throw new InvalidArgumentException(
                "Invalid filters mode \"{$mode}\". Allowed: ".implode(', ', self::FILTERS_IN_MODES).'.'
            );
        }
        $this->filtersIn = $mode;

        return $this;
    }

    /** @return list<Field> */
    public function filterFields(): array
    {
        return $this->filterFields;
    }

    public function findQueryableSelectFilter(string $name): ?Select
    {
        foreach ($this->filterFields as $field) {
            if ($field instanceof Select
                && $field->isIncluded()
                && $field->name === $name
                && $field->queryClosure() !== null
            ) {
                return $field;
            }
        }

        return null;
    }

    /**
     * Start the aside filters panel hidden until the toolbar button opens it.
     * The user's own toggle then wins on later visits. Only meaningful when
     * filtersIn('aside').
     */
    public function filtersCollapsed(bool $value = true): self
    {
        $this->opts['filtersCollapsed'] = $value;

        return $this;
    }

    /** Require an explicit Apply action before filter changes narrow the query. */
    public function deferFilters(bool $value = true): self
    {
        $this->opts['deferFilters'] = $value;

        return $this;
    }

    /** Number of grid columns for the filters form layout (1-12). */
    public function filtersFormColumns(int $columns): self
    {
        if ($columns < self::FILTERS_FORM_COLUMNS_MIN || $columns > self::FILTERS_FORM_COLUMNS_MAX) {
            throw new InvalidArgumentException(
                "Invalid filters form columns \"{$columns}\". Must be between ".
                self::FILTERS_FORM_COLUMNS_MIN.' and '.self::FILTERS_FORM_COLUMNS_MAX.'.'
            );
        }
        $this->opts['filtersFormColumns'] = $columns;

        return $this;
    }

    /**
     * Width of the filters modal. Only meaningful when filtersIn('modal').
     *
     * @param  string  $width  One of self::FILTERS_FORM_WIDTHS ('sm'|'md'|'lg'|'full')
     */
    public function filtersFormWidth(string $width): self
    {
        if (! in_array($width, self::FILTERS_FORM_WIDTHS, true)) {
            throw new InvalidArgumentException(
                "Invalid filters form width \"{$width}\". Allowed: ".implode(', ', self::FILTERS_FORM_WIDTHS).'.'
            );
        }
        $this->opts['filtersFormWidth'] = $width;

        return $this;
    }

    /**
     * Initial sort applied when the request carries no sort param. Feeds two
     * couplings: groups($column) requires defaultSort($column, ...) to be
     * set first (else it throws), and reorderable() writes its own
     * defaultSort for the reorder column unless one is already set — so call
     * defaultSort() before reorderable() only if you want to override it.
     */
    public function defaultSort(string $field, string $dir = 'asc'): self
    {
        $this->opts['defaultSort'] = ['field' => $field, 'dir' => $dir];

        return $this;
    }

    /**
     * Re-fetch the table's rows every $seconds, keeping the current rows on
     * screen with no loading overlay. The client pauses while the tab is
     * hidden or rows are selected, so a poll never drops a pending bulk
     * selection. The 5-second floor is enforced twice: below it this throws,
     * and the client clamps whatever reaches it.
     */
    public function poll(int $seconds): self
    {
        if ($seconds < self::MIN_POLL_SECONDS) {
            throw new InvalidArgumentException(
                'Table poll interval must be at least '.self::MIN_POLL_SECONDS.' seconds.'
            );
        }
        $this->opts['poll'] = $seconds;

        return $this;
    }

    /**
     * Group contiguous rows sharing $column's value under a header row.
     * Requires defaultSort($column, ...) first. $collapsible makes the header
     * a toggle that hides or shows its rows; $collapsed starts every group
     * closed and implies $collapsible.
     */
    public function groups(string $column, bool $collapsible = false, bool $collapsed = false): self
    {
        $sortField = $this->defaultSortSpec()['field'] ?? null;
        if ($sortField !== $column) {
            throw new InvalidArgumentException(
                "groups(\"{$column}\") requires defaultSort(\"{$column}\", ...) to be set first."
            );
        }
        $groups = ['column' => $column];
        if ($collapsible || $collapsed) {
            $groups['collapsible'] = true;
        }
        if ($collapsed) {
            $groups['collapsed'] = true;
        }
        $this->opts['groups'] = $groups;

        return $this;
    }

    /**
     * Configure pagination. Pagination is always active; this method just
     * customises the defaults.
     *
     * @param  list<int>  $options  Allowed perPage values shown in the UI.
     */
    public function paginate(int $perPage = 25, array $options = [10, 25, 50, 100]): self
    {
        $this->paginatePerPage = $perPage;
        $this->paginateOptions = $options;

        return $this;
    }

    /**
     * Page without a total: skip the count() query and fetch perPage + 1 rows to
     * know whether a next page exists. The footer shows previous/next, the
     * current "Page N" and the per-page selector, with no "X–Y of Z" range or
     * page-number list. For large tables where count() is the slow query; tab
     * counts still run their own count per tab.
     */
    public function simplePagination(bool $value = true): self
    {
        $this->simplePagination = $value;

        return $this;
    }

    /**
     * Render the table without its toolbar (search/filters/column-visibility)
     * or pagination footer — for embedding inside a section/card alongside
     * other content. Rows, badges, recordUrl, and perPage still apply.
     */
    public function embedded(bool $value = true): self
    {
        $this->opts['embedded'] = $value;

        return $this;
    }

    /**
     * Show/hide the search input and column-visibility dropdown as a pair.
     * Tabs and headerActions are unaffected. Filters (inline/modal) are
     * unaffected — they render alongside the toolbar regardless.
     */
    public function toolbar(bool $value = true): self
    {
        $this->opts['searchInput'] = $value;
        $this->opts['columnToggle'] = $value;

        return $this;
    }

    /** Show/hide just the search input in the toolbar. */
    public function searchInput(bool $value = true): self
    {
        $this->opts['searchInput'] = $value;

        return $this;
    }

    /** Show/hide just the column-visibility ("Columns") dropdown in the toolbar. */
    public function columnToggle(bool $value = true): self
    {
        $this->opts['columnToggle'] = $value;

        return $this;
    }

    /**
     * Actions rendered per row, e.g. Edit/Delete.
     *
     * @param  list<ActionBuilder|Node>  $actions  — plain actions render inline; wrap in S::dropdown()/actionGroup() to collapse into a menu.
     */
    public function rowActions(array $actions): self
    {
        $this->opts['rowActions'] = $actions;

        return $this;
    }

    /**
     * Set the row-click action: clicking a row triggers the named row action.
     * Interpolated client-side; must match a name in rowActions().
     */
    public function rowClick(string $actionName): self
    {
        $this->opts['rowClick'] = $actionName;

        return $this;
    }

    /** Placeholder text for the search input (defaults to a generic i18n string). */
    public function searchPlaceholder(string $text): self
    {
        $this->opts['searchPlaceholder'] = $text;

        return $this;
    }

    /** Customize the empty-table message. $icon is a registered client icon name. */
    public function emptyState(string $heading, ?string $description = null, ?string $icon = null): self
    {
        $this->opts['emptyState'] = array_filter(
            ['heading' => $heading, 'description' => $description, 'icon' => $icon],
            fn ($v) => $v !== null,
        );

        return $this;
    }

    /**
     * Actions rendered above the table (e.g. a Create button).
     *
     * @param  list<ActionBuilder|Node>  $actions
     */
    public function headerActions(array $actions): self
    {
        $this->opts['headerActions'] = $actions;

        return $this;
    }

    /**
     * Make each row a link. $resolver receives the row (the Eloquent model, or
     * the stdClass for DB::table() rows) and returns a URL; the client
     * navigates there on row click. Never serialized.
     */
    public function recordUrl(Closure $resolver): self
    {
        $this->recordUrlResolver = $resolver;
        $this->opts['recordUrl'] = true;

        return $this;
    }

    /** Open the record URL in a new browser tab. */
    public function openRecordUrlInNewTab(bool $newTab = true): self
    {
        $this->opts['recordUrlNewTab'] = $newTab;

        return $this;
    }

    public function recordUrlResolver(): ?Closure
    {
        return $this->recordUrlResolver;
    }

    /**
     * Enable drag-and-drop row reordering, persisting order to $column.
     * The reorder column becomes the default sort so the persisted order
     * survives a reload — an explicit defaultSort() set earlier still wins.
     *
     * Without $using the package writes each id's index to $column itself,
     * as a query update in one transaction: no model events fire. Pass
     * $using to persist the order yourself (a repository method, a cache
     * flush): fn (list<int|string> $ids, Builder $query) receives the ids in
     * their new order, already checked against the table's query scope, and
     * replaces the package's write. Return Effects to replace the default
     * refreshTable. Never serialized.
     */
    public function reorderable(string $column = 'sort_order', ?Closure $using = null): self
    {
        $this->opts['reorder'] = ['column' => $column];
        $this->opts['defaultSort'] ??= ['field' => $column, 'dir' => 'asc'];
        $this->reorderClosure = $using;

        return $this;
    }

    /** True when softDeletes() added row actions that read each row's `_trashed`. */
    public function hasTrashedMarker(): bool
    {
        return $this->marksTrashed;
    }

    /** Reorder column when reordering is enabled, else null. */
    public function reorderColumn(): ?string
    {
        return $this->opts['reorder']['column'] ?? null;
    }

    /** The reorderable() $using closure, or null when the package writes the order itself. */
    public function reorderClosure(): ?Closure
    {
        return $this->reorderClosure;
    }

    /**
     * True when an action named $name sits in this table's header or bulk
     * actions, a group or dropdown there included. The export endpoint uses
     * it to keep an export action from reading another table.
     */
    public function hasHeaderOrBulkAction(string $name): bool
    {
        $pending = [...($this->opts['headerActions'] ?? []), ...($this->opts['bulkActions'] ?? [])];
        while ($pending !== []) {
            $entry = array_pop($pending);
            if ($entry instanceof ActionBuilder || ($entry instanceof Node && $entry->kind === 'action')) {
                if ($entry->name === $name) {
                    return true;
                }

                continue;
            }
            array_push($pending, ...StructureWalk::descendants($entry));
        }

        return false;
    }

    /**
     * True when an action named $name runs from this table's bulk actions:
     * one of them, inside a group or dropdown there, or a submit inside a bulk
     * action's modal. A bulk action that acts on "all matching rows" reads
     * this table's query, so only those may.
     */
    public function hasBulkAction(string $name): bool
    {
        return $this->runsAction('bulkActions', $name);
    }

    /**
     * True when an action named $name runs from this table's row actions: one
     * of them, inside a group or dropdown there, or a submit inside its modal.
     */
    public function hasRowAction(string $name): bool
    {
        return $this->runsAction('rowActions', $name);
    }

    private function runsAction(string $slot, string $name): bool
    {
        $pending = ChildInclusion::filter(array_values($this->opts[$slot] ?? []));
        while ($pending !== []) {
            $node = StructureWalk::resolveActionNode(array_pop($pending));
            if ($node === null) {
                continue;
            }
            if ($node->kind === 'action' && $node->name === $name) {
                return true;
            }
            array_push($pending, ...StructureWalk::actionSearchDescendants($node));
        }

        return false;
    }

    /** Actions available for a selection of rows, shown once at least one row is checked. @param  list<ActionBuilder>  $actions */
    public function bulkActions(array $actions): self
    {
        $this->opts['bulkActions'] = $actions;

        return $this;
    }

    /**
     * Soft-delete convenience layer over existing primitives: prepends
     * active/trashed/all tabs and appends restore/forceDelete row + bulk
     * actions. Each part opts out via $options. Everything MERGES with config
     * already set, so call this AFTER your own tabs()/rowActions()/bulkActions().
     *
     * The active tab lands first so it is the default; the global SoftDeletes
     * scope hides trashed rows until the consumer switches tabs. Restore and
     * force delete show only on trashed rows: each row carries `_trashed`.
     *
     * @param  class-string  $model  A model using the SoftDeletes trait.
     * @param  array{rowActions?: bool, bulkActions?: bool, tabs?: bool}  $options
     */
    public function softDeletes(S $s, string $model, array $options = []): self
    {
        $opts = [...['rowActions' => true, 'bulkActions' => true, 'tabs' => true], ...$options];

        if ($opts['tabs']) {
            $this->tabs([...self::trashedTabs(), ...$this->tabObjects]);
        }
        if ($opts['rowActions']) {
            $existing = $this->opts['rowActions'] ?? [];
            $onlyTrashed = Cond::not(Cond::truthy('_trashed'));
            $this->opts['rowActions'] = [
                ...$existing,
                RestoreAction::make($s, $model)->hiddenIf($onlyTrashed),
                ForceDeleteAction::make($s, $model)->hiddenIf($onlyTrashed),
            ];
            $this->marksTrashed = true;
        }
        if ($opts['bulkActions']) {
            $existing = $this->opts['bulkActions'] ?? [];
            $this->opts['bulkActions'] = [...$existing, RestoreAction::bulk($s, $model), ForceDeleteAction::bulk($s, $model)];
        }

        return $this;
    }

    /**
     * Escape hatch: writes $key directly into the serialized table node
     * options, bypassing any dedicated fluent method. Key names are NOT
     * validated against the schema — a typo or unsupported key ships
     * silently. Prefer a real fluent method when one exists; use this only
     * for a wire key with no builder support yet.
     */
    public function set(string $key, mixed $value): self
    {
        $this->opts[$key] = $value;

        return $this;
    }

    /**
     * All searchable fields: table-level list + per-column searchable() columns.
     * A column gated out by hidden()/visible() contributes nothing, so its value
     * cannot be probed through search while the cell stays on the server.
     *
     * @return list<string>
     */
    public function searchableFields(): array
    {
        $fields = $this->searchable;
        foreach ($this->visibleColumns() as $col) {
            foreach ($this->searchableNamesFor($col) as $name) {
                if (! in_array($name, $fields, true)) {
                    $fields[] = $name;
                }
            }
        }

        return $fields;
    }

    /** @return list<string> */
    private function searchableNamesFor(Column $col): array
    {
        $children = $col->groupColumns();
        if ($children === []) {
            return $col->isSearchable() ? [$col->name] : [];
        }
        if ($col->isSearchable()) {
            return array_map(fn (Column $child) => $child->name, $children);
        }
        $names = [];
        foreach ($children as $child) {
            if ($child->isSearchable()) {
                $names[] = $child->name;
            }
        }

        return $names;
    }

    /** @return list<string> Visible column names with individuallySearchable() enabled. */
    public function individuallySearchableColumns(): array
    {
        $names = [];
        foreach ($this->visibleColumns() as $col) {
            if ($col->isIndividuallySearchable()) {
                $names[] = $col->name;
            }
        }

        return $names;
    }

    /** @return list<string> Column names declared translatable, group children included */
    public function translatableColumns(): array
    {
        $names = [];
        foreach ($this->visibleLeafColumns() as $col) {
            if ($col->isTranslatable()) {
                $names[] = $col->name;
            }
        }

        return $names;
    }

    /**
     * All Column instances regardless of visibility — for projection pipeline.
     *
     * @return list<Column>
     */
    public function allColumns(): array
    {
        return $this->columnObjects;
    }

    /**
     * Visible Column instances only — for wire serialization.
     *
     * @return list<Column>
     */
    public function visibleColumns(): array
    {
        return array_values(array_filter($this->columnObjects, fn (Column $c) => $c->isVisible()));
    }

    /**
     * Names of visible columns that are explicitly declared sortable — a
     * gated-out column would otherwise leak its ordering. Group children are
     * unfolded: a group header sorts by its first sortable child. The
     * default-sort field is always implicitly allowed.
     *
     * @return list<string>
     */
    public function sortableColumnNames(): array
    {
        $names = [];
        foreach ($this->visibleLeafColumns() as $col) {
            if ($col->isSortable()) {
                $names[] = $col->name;
            }
        }

        return $names;
    }

    /** The declared Column matching $name (a group child included), or null when there is none. */
    public function findColumn(string $name): ?Column
    {
        foreach ($this->columnObjects as $col) {
            if ($col->name === $name) {
                return $col;
            }
            foreach ($col->groupColumns() as $child) {
                if ($child->name === $name) {
                    return $child;
                }
            }
        }

        return null;
    }

    /**
     * Visible leaf columns that declare summarize(), in display order.
     *
     * @return list<Column>
     */
    public function summarizedColumns(): array
    {
        return array_values(array_filter($this->visibleLeafColumns(), fn (Column $c) => $c->getSummaries() !== []));
    }

    /**
     * Visible columns with each group replaced by its children — the columns
     * that carry a value of their own.
     *
     * @return list<Column>
     */
    private function visibleLeafColumns(): array
    {
        $leaves = [];
        foreach ($this->visibleColumns() as $col) {
            $children = $col->groupColumns();
            foreach ($children === [] ? [$col] : $children as $leaf) {
                $leaves[] = $leaf;
            }
        }

        return $leaves;
    }

    /** @return array{field: string, dir: string}|null */
    public function defaultSortSpec(): ?array
    {
        /** @var array{field: string, dir: string}|null */
        return $this->opts['defaultSort'] ?? null;
    }

    /** Column the rows are grouped by, or null when groups() was not called. */
    public function getGroupsColumn(): ?string
    {
        return $this->opts['groups']['column'] ?? null;
    }

    /** @return array{perPage: int, options: list<int>, simple?: true} */
    public function paginationSpec(): array
    {
        $spec = [
            'perPage' => $this->paginatePerPage,
            'options' => $this->paginateOptions,
        ];
        if ($this->simplePagination) {
            $spec['simple'] = true;
        }

        return $spec;
    }

    public function isSimplePagination(): bool
    {
        return $this->simplePagination;
    }

    public function toNode(): Node
    {
        $opts = $this->opts;
        foreach (['rowActions', 'headerActions', 'bulkActions'] as $key) {
            if (isset($opts[$key])) {
                $opts[$key] = S::normalizeChildren($opts[$key]);
            }
        }
        if ($this->filterFields !== []) {
            $opts['filters'] = array_map(fn (Field $f) => $f->toNode(), S::normalizeChildren($this->filterFields));
            $opts['filtersIn'] = $this->filtersIn ?? 'modal';
        }
        if ($this->tabObjects !== []) {
            $opts['tabs'] = array_map(fn (Tab $t) => $t->toWire(), $this->tabObjects);
        }

        $columns = array_map(
            fn (Column $c) => $c->jsonSerialize(),
            S::normalizeChildren($this->visibleColumns()),
        );

        // Pagination always present on wire
        $opts['pagination'] = $this->paginationSpec();
        // The client shows the search input from this list only, so a column's
        // searchable() joins it: the input appears for whatever the server searches.
        $searchable = $this->searchableFields();
        if ($searchable !== []) {
            $opts['searchable'] = $searchable;
        }

        // The verdict rides onto the Node: a table is usually placed as
        // ->toNode(), and the container filters Nodes, not builders.
        return (new Node('table', [
            ...$opts,
            'name' => $this->name,
            'columns' => $columns,
        ], $this->name))->when($this->isIncluded());
    }

    /** @return array<string, mixed> */
    public function jsonSerialize(): array
    {
        return $this->toNode()->jsonSerialize();
    }

    // -------------------------------------------------------------------------
    // Internals
    // -------------------------------------------------------------------------

    /** @param  array<string, true>  $seen */
    private function claimColumnName(array &$seen, string $name): void
    {
        if (isset($seen[$name])) {
            throw new InvalidArgumentException("Duplicate column name \"{$name}\".");
        }
        $seen[$name] = true;
    }

    private function assertUniqueColumnNames(): void
    {
        $seen = [];
        foreach ($this->columnObjects as $col) {
            $this->claimColumnName($seen, $col->name);
            foreach ($col->groupColumns() as $child) {
                $this->claimColumnName($seen, $child->name);
            }
        }
    }

    /**
     * Sticky columns stack from the left edge, so they must be the leading run
     * of the column list — a pinned column after a scrolling one would slide
     * over it. Inside a group the group itself is the column that pins.
     */
    private function assertStickyColumnsLead(): void
    {
        $leading = true;
        foreach ($this->columnObjects as $col) {
            self::assertNoStickyGroupChildren($col);
            if ($col->isSticky() && ! $leading) {
                throw new InvalidArgumentException(
                    "Column \"{$col->name}\": sticky columns must come first in columns().",
                );
            }
            $leading = $leading && $col->isSticky();
        }
    }

    private static function assertNoStickyGroupChildren(Column $group): void
    {
        foreach ($group->groupColumns() as $child) {
            if ($child->isSticky()) {
                throw new InvalidArgumentException(
                    "Column \"{$child->name}\": sticky() goes on the group \"{$group->name}\", not on its children.",
                );
            }
        }
    }

    /**
     * Build a Column from a legacy raw array like
     * ['name' => 'title', 'label' => 'Title', 'kind' => 'text', 'translatable' => true].
     *
     * @param  array<string, mixed>  $raw
     */
    private static function columnFromArray(array $raw): Column
    {
        $col = Column::make((string) ($raw['name'] ?? ''));
        if (isset($raw['label'])) {
            $col->label((string) $raw['label']);
        }
        if (isset($raw['kind'])) {
            $col->kind((string) $raw['kind']);
        }
        if (($raw['translatable'] ?? false) === true) {
            $col->translatable();
        }
        if (($raw['sortable'] ?? false) === true) {
            $col->sortable();
        }
        if (($raw['searchable'] ?? false) === true) {
            $col->searchable();
        }

        return $col;
    }

    /**
     * The three soft-delete tabs, active first. Active carries an identity
     * closure: the global SoftDeletes scope already hides trashed rows.
     *
     * @return list<Tab>
     */
    private static function trashedTabs(): array
    {
        return [
            Tab::make('active')->label(__('tbtop-admin::admin.table.tabs.active'))->query(fn ($q) => $q),
            Tab::make('trashed')->label(__('tbtop-admin::admin.table.tabs.trashed'))->query(fn ($q) => $q->onlyTrashed()),
            Tab::make('withTrashed')->label(__('tbtop-admin::admin.table.tabs.all'))->query(fn ($q) => $q->withTrashed()),
        ];
    }
}
