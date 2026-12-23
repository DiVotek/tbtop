<?php

namespace Tbtop\Admin\Dsl;

use InvalidArgumentException;
use Tbtop\Admin\Dsl\Fields\Boolean;
use Tbtop\Admin\Dsl\Fields\Checkbox;
use Tbtop\Admin\Dsl\Fields\CheckboxList;
use Tbtop\Admin\Dsl\Fields\Colorpicker;
use Tbtop\Admin\Dsl\Fields\Date;
use Tbtop\Admin\Dsl\Fields\Daterange;
use Tbtop\Admin\Dsl\Fields\Datetime;
use Tbtop\Admin\Dsl\Fields\Embed;
use Tbtop\Admin\Dsl\Fields\Field;
use Tbtop\Admin\Dsl\Fields\InFilter;
use Tbtop\Admin\Dsl\Fields\Keyvalue;
use Tbtop\Admin\Dsl\Fields\MediaPicker;
use Tbtop\Admin\Dsl\Fields\Number;
use Tbtop\Admin\Dsl\Fields\Otp;
use Tbtop\Admin\Dsl\Fields\Password;
use Tbtop\Admin\Dsl\Fields\Radio;
use Tbtop\Admin\Dsl\Fields\Relation;
use Tbtop\Admin\Dsl\Fields\Repeater;
use Tbtop\Admin\Dsl\Fields\Richtext;
use Tbtop\Admin\Dsl\Fields\Select;
use Tbtop\Admin\Dsl\Fields\Slider;
use Tbtop\Admin\Dsl\Fields\Slug;
use Tbtop\Admin\Dsl\Fields\Tags;
use Tbtop\Admin\Dsl\Fields\Text;
use Tbtop\Admin\Dsl\Fields\Textarea;
use Tbtop\Admin\Dsl\Fields\Time;
use Tbtop\Admin\Dsl\Fields\ToggleButtons;
use Tbtop\Admin\Dsl\Fields\Upload;

/**
 * Structure DSL entry — mirrors the client `s.*` builders; collects request-scoped form/action registries.
 *
 * @method Text text(string $name)
 * @method Textarea textarea(string $name)
 * @method Password password(string $name)
 * @method Otp otp(string $name)
 * @method Number number(string $name)
 * @method Date date(string $name)
 * @method Datetime datetime(string $name)
 * @method Time time(string $name)
 * @method Daterange daterange(string $name)
 * @method \Tbtop\Admin\Dsl\Fields\Boolean boolean(string $name)
 * @method Select select(string $name)
 * @method Radio radio(string $name)
 * @method Tags tags(string $name)
 * @method Checkbox checkbox(string $name)
 * @method Colorpicker colorpicker(string $name)
 * @method Keyvalue keyvalue(string $name)
 * @method Slug slug(string $name)
 * @method Upload upload(string $name)
 * @method MediaPicker media(string $name)
 * @method Relation relation(string $name)
 * @method Repeater repeater(string $name)
 * @method Richtext richtext(string $name)
 * @method CheckboxList checkboxlist(string $name)
 * @method ToggleButtons togglebuttons(string $name)
 * @method Slider slider(string $name)
 *
 * The `in` kind is deliberately absent above: it is filter-bar only and is
 * reached through inFilter(), not __call.
 */
final class S
{
    /** @var array<string, class-string<Field>> */
    private static array $kindMap = [];

    /**
     * Built-in kind identifiers, exposed for test datasets.
     *
     * @var list<string>
     */
    public const BUILT_IN_KINDS = [
        'text', 'textarea', 'password', 'otp', 'number', 'date', 'datetime', 'boolean',
        'select', 'radio', 'tags', 'in', 'checkbox', 'colorpicker', 'keyvalue',
        'slug', 'upload', 'media', 'relation', 'repeater', 'richtext', 'daterange',
        'checkboxlist', 'togglebuttons', 'slider', 'time',
    ];

    private readonly PageNames $names;

    public function __construct()
    {
        $this->names = new PageNames;
    }

    // -------------------------------------------------------------------------
    // Registry
    // -------------------------------------------------------------------------

    /**
     * Register a custom field kind. $fieldClass must extend Field.
     *
     * A $kind colliding with a public S method (section, table, form, ...) is
     * unreachable — PHP resolves the method before __call. Overriding a
     * built-in kind works but is unsupported; don't rely on it.
     *
     * @param  class-string  $fieldClass
     */
    public static function register(string $kind, string $fieldClass): void
    {
        if (! is_subclass_of($fieldClass, Field::class)) {
            throw new InvalidArgumentException(
                "Cannot register \"{$fieldClass}\" for kind \"{$kind}\": class must extend ".Field::class.'.',
            );
        }
        self::kindMap()[$kind] = $fieldClass;
    }

    /** Instantiate a field by kind string — used by __call and parity tests. */
    public static function makeField(string $kind, string $name): Field
    {
        $map = self::kindMap();
        if (! isset($map[$kind])) {
            throw new InvalidArgumentException("Unknown field kind \"{$kind}\".");
        }

        return $map[$kind]::make($name);
    }

    /**
     * Snapshot of the bootstrapped kind→class map (built-ins plus any
     * registered overrides). Read-only copy — parity tests assert its keys
     * against BUILT_IN_KINDS so the two PHP lists cannot silently drift.
     *
     * @return array<string, class-string<Field>>
     */
    public static function builtInKindClasses(): array
    {
        return self::kindMap();
    }

    // -------------------------------------------------------------------------
    // Magic dispatch
    // -------------------------------------------------------------------------

    /** @param  list<mixed>  $args */
    public function __call(string $kind, array $args): Field
    {
        $name = $args[0] ?? null;
        if (! is_string($name)) {
            throw new InvalidArgumentException("Field \"{$kind}\" needs a name as first argument.");
        }

        return self::makeField($kind, $name);
    }

    /** Generic multi-value IN filter: fixed option list, applies WHERE col IN (...). */
    public function inFilter(string $name): InFilter
    {
        return InFilter::make($name);
    }

    // -------------------------------------------------------------------------
    // Layout builders
    // -------------------------------------------------------------------------

    /**
     * Vertical flex container. $opts accepts 'class', 'gap', 'colSpan',
     * 'colStart', plus the meta keys (id, hidden, disabled, hiddenIf, disabledIf).
     *
     * @param  list<mixed>  $children
     * @param  array<string, mixed>  $opts
     */
    public function stack(array $children, array $opts = []): Node
    {
        self::assertKnownKeys('stack', $opts, ['class', 'gap', 'colSpan', 'colStart', ...Meta::keys()]);
        self::validateColumnPlacement($opts);

        return self::layout('stack', $children, $opts);
    }

    /**
     * Horizontal flex container. $opts accepts 'class', 'gap', 'colSpan',
     * 'colStart', plus the meta keys (id, hidden, disabled, hiddenIf, disabledIf).
     *
     * @param  list<mixed>  $children
     * @param  array<string, mixed>  $opts
     */
    public function row(array $children, array $opts = []): Node
    {
        self::assertKnownKeys('row', $opts, ['class', 'gap', 'colSpan', 'colStart', ...Meta::keys()]);
        self::validateColumnPlacement($opts);

        return self::layout('row', $children, $opts);
    }

    /**
     * Flex layout node with explicit direction and optional alignment options.
     *
     * @param  list<mixed>  $children
     * @param  'row'|'col'  $direction
     * @param  'start'|'center'|'end'|'between'|'around'|'evenly'|null  $justify
     * @param  'start'|'center'|'end'|'stretch'|'baseline'|null  $align
     * @param  'card'|null  $variant  'card' renders a compact bordered toolbar strip
     * @param  string|null  $class  Extra Tailwind classes merged onto the root element
     */
    public function flex(
        array $children,
        string $direction = 'row',
        ?string $justify = null,
        ?string $align = null,
        ?int $gap = null,
        bool $wrap = false,
        ?string $variant = null,
        ?string $class = null,
    ): Node {
        FlexValidator::direction($direction);
        if ($justify !== null) {
            FlexValidator::justify($justify);
        }
        if ($align !== null) {
            FlexValidator::align($align);
        }
        if ($gap !== null) {
            FlexValidator::gap($gap);
        }
        if ($variant !== null) {
            FlexValidator::variant($variant);
        }

        $opts = ['direction' => $direction, 'children' => $children];
        if ($justify !== null) {
            $opts['justify'] = $justify;
        }
        if ($align !== null) {
            $opts['align'] = $align;
        }
        if ($gap !== null) {
            $opts['gap'] = $gap;
        }
        if ($wrap) {
            $opts['wrap'] = true;
        }
        if ($variant !== null) {
            $opts['variant'] = $variant;
        }
        if ($class !== null) {
            $opts['class'] = $class;
        }

        return new Node('flex', $opts);
    }

    /**
     * Grid layout. `cols` accepts an int (1-8, back-compat: single column
     * below md) or a breakpoint object {sm?, md?, lg?, xl?} (each 1-8).
     * `gap` (0-12, default 4) reuses the flex gap-N scale. `class` merges
     * extra Tailwind classes onto the root element.
     *
     * @param  array{cols?: int|array<string, int>, gap?: int, class?: string, colSpan?: int|array<string, int>, colStart?: int|array<string, int>}  $opts
     * @param  list<mixed>  $children
     */
    public function grid(array $opts, array $children): Node
    {
        self::assertKnownKeys('grid', $opts, ['cols', 'gap', 'class', 'colSpan', 'colStart', ...Meta::keys()]);
        self::validateColumnPlacement($opts);

        if (isset($opts['cols'])) {
            ColumnsValidator::validate($opts['cols'], 'grid cols');
        }
        if (isset($opts['gap'])) {
            FlexValidator::gap((int) $opts['gap'], 'grid gap');
        }

        return self::layout('grid', $children, $opts);
    }

    /**
     * Card section. Accepted $opts keys: 'title', 'description' (muted text
     * under the title), 'icon' (string name or {name, position}), 'aside'
     * (a child node rendered as a right-side column of the body on wide screens;
     * stays visible when collapsed), 'collapsible' (bool, default false),
     * 'collapsed' (bool, only relevant when collapsible), 'columns'
     * (int|breakpoint-object — lays out the section's children in a grid
     * instead of a stack), 'actions' (list of ActionBuilder — buttons
     * right-aligned in the header row; a section with actions and no title
     * still renders a header; when()/authorize() filtering applies),
     * 'url' (non-empty string — the whole section becomes one link, like a
     * linked Stat; interactive content inside it, such as header actions or a
     * collapsible toggle, sits inside that link and navigates with it),
     * 'openUrlInNewTab' (bool — opens 'url' in a new tab; no effect without
     * 'url'), 'variant' ('card'|'plain' — 'card' wraps the section in a
     * bordered card with an inline header; 'plain' renders the title as an
     * uppercase muted label. Omitted = current stack render), 'class' (extra
     * Tailwind classes merged onto the section's root element). All variants
     * retain the same description, icon, actions, aside, and collapsible
     * behavior; the variant changes visual chrome only. Deprecated (removed in
     * 1.0): 'action' (['label' => string, 'url' => string]) — rewritten into one
     * link-styled 'actions' entry; cannot be combined with 'actions'.
     *
     * @param  array<string, mixed>  $opts
     * @param  list<mixed>  $children
     */
    public function section(array $opts, array $children): Node
    {
        self::assertKnownKeys('section', $opts, [
            'title', 'description', 'icon', 'aside', 'collapsible', 'collapsed',
            'columns', 'action', 'actions', 'url', 'openUrlInNewTab', 'variant', 'class', 'colSpan', 'colStart',
            ...Meta::keys(),
        ], static fn (string $key): string => $key === 'label' ? " Did you mean 'title'?" : '');
        self::validateColumnPlacement($opts);

        if (isset($opts['columns'])) {
            ColumnsValidator::validate($opts['columns'], 'section columns');
        }
        if (isset($opts['icon'])) {
            $opts['icon'] = self::normalizeIcon($opts['icon']);
        }
        if (isset($opts['variant'])) {
            $opts['variant'] = self::normalizeSectionVariant($opts['variant']);
        }

        return self::layout('section', $children, SectionOptions::normalize($opts));
    }

    /**
     * Rejects any $opts key not in $allowed, naming the offending key and
     * listing the allowed set. $allowed should include every builder-specific
     * key plus every key `Meta::split` pulls into node meta (Meta::keys()) —
     * both are valid input to a layout builder.
     *
     * @param  array<string, mixed>  $opts
     * @param  list<string>  $allowed
     * @param  (callable(string): string)|null  $suggest  Optional per-key hint appended to the error message.
     */
    private static function assertKnownKeys(string $context, array $opts, array $allowed, ?callable $suggest = null): void
    {
        foreach (array_keys($opts) as $key) {
            if (in_array($key, $allowed, true)) {
                continue;
            }

            $suggestion = $suggest !== null ? $suggest($key) : '';

            throw new InvalidArgumentException(
                "Unknown {$context} option \"{$key}\".{$suggestion} Allowed: ".implode(', ', $allowed).'.'
            );
        }
    }

    private static function normalizeSectionVariant(mixed $variant): string
    {
        $allowed = ['card', 'plain'];
        if (! is_string($variant) || ! in_array($variant, $allowed, true)) {
            throw new InvalidArgumentException(
                "Invalid section variant \"{$variant}\". Allowed: ".implode(', ', $allowed).'.'
            );
        }

        return $variant;
    }

    /** @param  string|array{name: string, position?: string}  $icon @return array{name: string, position: string} */
    private static function normalizeIcon(string|array $icon): array
    {
        return is_array($icon)
            ? ['name' => $icon['name'], 'position' => $icon['position'] ?? 'left']
            : ['name' => $icon, 'position' => 'left'];
    }

    /**
     * Collapsible layout node: a section with a chevron toggle.
     * $opts must include 'label'; 'collapsed' defaults to false.
     *
     * @param  array<string, mixed>  $opts
     * @param  list<mixed>  $children
     */
    public function collapsible(array $opts, array $children): Node
    {
        self::assertKnownKeys('collapsible', $opts, ['label', 'collapsed', 'colSpan', 'colStart', ...Meta::keys()]);
        self::validateColumnPlacement($opts);

        $opts = array_merge(['collapsed' => false], $opts);

        return self::layout('collapsible', $children, $opts);
    }

    /**
     * Fixed-width (w-80) side column: place it as a sibling of the main
     * content inside row()/flex() — row([tabs, aside]) is the detail-page
     * shape. It does not stick on scroll. Not the same as
     * section(['aside' => node]), which is a column inside one card. $opts supports 'class' (extra Tailwind classes merged
     * onto the root element).
     *
     * @param  list<mixed>  $children
     * @param  array{class?: string, colSpan?: int|array<string, int>, colStart?: int|array<string, int>}  $opts
     */
    public function aside(array $children, array $opts = []): Node
    {
        self::assertKnownKeys('aside', $opts, ['class', 'colSpan', 'colStart', ...Meta::keys()]);
        self::validateColumnPlacement($opts);

        return self::layout('aside', $children, $opts);
    }

    /**
     * Action-group node: a button group or dropdown containing multiple action items.
     *
     * @param  list<ActionBuilder>  $actions
     * @param  'buttons'|'dropdown'|null  $as  Render mode — null omits the key (client defaults to buttons).
     */
    public function actionGroup(string $label, array $actions, ?string $as = null): Node
    {
        $opts = ['label' => $label, 'children' => $actions];
        if ($as !== null) {
            $opts['as'] = $as;
        }

        return new Node('actionGroup', $opts);
    }

    /**
     * Explicit dropdown grouping — its actions render inside a menu (never inline),
     * even for a single action. Sugar over actionGroup(..., 'dropdown').
     *
     * @param  list<ActionBuilder>  $actions
     */
    public function dropdown(string $label, array $actions): Node
    {
        return $this->actionGroup($label, $actions, 'dropdown');
    }

    /**
     * The pass for child lists Node cannot recognise on its own: the
     * table-specific keys (columns, filters, rowActions/headerActions/
     * bulkActions) and anything not yet inside a node's options. Plain
     * 'children'/'fields' need no call here — Node filters those in its
     * constructor, so every node is covered however it was built.
     *
     * @param  list<mixed>  $children
     * @return list<mixed>
     */
    public static function normalizeChildren(array $children): array
    {
        return ChildInclusion::filter($children);
    }

    /** Single-value counterpart of normalizeChildren(): null when excluded. */
    public static function normalizeChild(mixed $child): mixed
    {
        return ChildInclusion::includes($child) ? $child : null;
    }

    /**
     * Cascade ->translatable() onto every Field in $children (recursive).
     * A field that explicitly called ->translatable(false) is skipped.
     *
     * @param  list<mixed>  $children
     * @return list<mixed>
     */
    public static function cascadeTranslatable(array $children): array
    {
        return array_map(static function (mixed $child): mixed {
            if (($child instanceof Field)
                && ! $child->isTranslatableOptedOut()
                && ! $child->isTranslatableField()
            ) {
                return $child->translatable();
            }
            if ($child instanceof Node) {
                return $child->translatable();
            }

            return $child;
        }, $children);
    }

    /** Static text block. There is no bare heading(): a heading is displayText()->variant('heading'). */
    public function displayText(string $content): TextBlock
    {
        return TextBlock::make($content);
    }

    /**
     * HTML block, sanitized server-side by default (scripts, event handlers and
     * javascript: URLs are dropped). Chain ->trusted() to emit author-controlled
     * markup unchanged.
     */
    public function displayHtml(string $rawHtml): HtmlBlock
    {
        return HtmlBlock::make($rawHtml);
    }

    /**
     * Markdown display block — converts markdown to HTML server-side and emits
     * a `displayHtml` wire node. Embedded HTML is stripped by default; call
     * ->allowHtml() on the returned block to pass it through.
     */
    public function markdown(string $content): MarkdownBlock
    {
        return MarkdownBlock::make($content);
    }

    /** Horizontal rule. */
    public function displayDivider(): Node
    {
        return new Node('displayDivider');
    }

    /** Inline alert/callout box; chain ->color() / ->title() on the returned block. */
    public function displayAlert(string $message): AlertBlock
    {
        return AlertBlock::make($message);
    }

    /**
     * Read-only display of one value, formatted like a table column. The author
     * passes the value directly; chain a kind-sugar method (->badge / ->boolean
     * / ->icon / ->money / ->date / ->datetime / ->number) on the result. It has
     * no label of its own — pair it with a displayText() heading, or use
     * displayKeyValue() for labelled pairs.
     */
    public function displayValue(mixed $value): DisplayValueBlock
    {
        return DisplayValueBlock::make($value);
    }

    /**
     * Read-only full-size image (or file-download link via ->asLink()). The
     * author passes a URL they already hold; chain ->alt() / ->caption().
     */
    public function displayImage(string $src): DisplayImageBlock
    {
        return DisplayImageBlock::make($src);
    }

    /**
     * Read-only render of a stored Lexical SerializedEditorState map.
     *
     * @param  array<string, mixed>  $state
     */
    public function displayRichtext(array $state): DisplayRichtextBlock
    {
        return DisplayRichtextBlock::make($state);
    }

    /**
     * Read-only <dl> map render of key/value pairs.
     *
     * @param  array<string, mixed>  $map
     */
    public function displayKeyValue(array $map): DisplayKeyValueBlock
    {
        return DisplayKeyValueBlock::make($map);
    }

    /**
     * Tab container. Each tab needs 'body' (a single node) XOR 'children' (a
     * list, optionally laid out via 'columns'), plus a 'label' or 'name' to
     * derive one from. Pass 'name' in $opts to make this a named tabs block
     * (every tab then also needs its own unique 'name', for URL/state addressing).
     * Mark one tab 'active' => true to open it by default instead of the first;
     * when several are marked, the last one wins. $opts also accepts 'colSpan'
     * and 'colStart' to place the whole block within a parent grid.
     *
     * @param  list<array{name?: string, label?: string, body?: mixed, children?: list<mixed>, columns?: int|array<string, int>, icon?: string|array{name: string, position?: string}, badge?: string|int, active?: bool}>  $tabs  Each entry needs 'body' XOR 'children' ('columns' only applies with 'children')
     * @param  array<string, mixed>  $opts
     */
    public function tabs(array $tabs, array $opts = []): Node
    {
        self::assertKnownKeys('tabs', $opts, ['name', 'colSpan', 'colStart', ...Meta::keys()]);
        self::validateColumnPlacement($opts);
        [$options, $meta] = Meta::split($opts);
        $name = $options['name'] ?? null;
        unset($options['name']);
        if ($name !== null && (! is_string($name) || $name === '')) {
            throw new InvalidArgumentException('Named tabs block needs a non-empty string name.');
        }
        $items = array_map(fn (array $tab) => self::normalizeTab($tab, $name !== null), $tabs);
        if ($name !== null) {
            $names = array_column($items, 'name');
            if (count(array_unique($names)) !== count($names)) {
                throw new InvalidArgumentException("Duplicate tab name on tabs block \"{$name}\".");
            }
        }

        return new Node('tabs', [...$options, 'tabs' => $items], $name, $meta);
    }

    /**
     * Normalize a form-tab entry to the wire shape. Either 'body' (a single
     * Node) or 'children' (a list, optionally laid out via 'columns') must
     * be given, not both.
     *
     * @param  array<string, mixed>  $tab
     * @return array<string, mixed>
     */
    private static function normalizeTab(array $tab, bool $needsName): array
    {
        $name = $tab['name'] ?? null;
        if ($name !== null && (! is_string($name) || $name === '')) {
            throw new InvalidArgumentException('Tab name must be a non-empty string.');
        }
        if ($needsName && $name === null) {
            throw new InvalidArgumentException('Every tab in a named tabs block needs a name.');
        }
        $label = $tab['label'] ?? $name;
        if (! is_string($label) || $label === '') {
            throw new InvalidArgumentException('Tab needs a label or name.');
        }

        $tab['label'] = $label;
        $out = [
            ...($name !== null ? ['name' => $name] : []),
            'label' => $label,
            'body' => self::normalizeTabBody($tab),
        ];
        if (isset($tab['icon'])) {
            $out['icon'] = self::normalizeIcon($tab['icon']);
        }
        if (isset($tab['badge'])) {
            $out['badge'] = (string) $tab['badge'];
        }
        if (($tab['active'] ?? false) === true) {
            $out['active'] = true;
        }

        return $out;
    }

    /** @param  array<string, mixed>  $tab */
    private static function normalizeTabBody(array $tab): mixed
    {
        if (isset($tab['body'])) {
            if (isset($tab['children']) || isset($tab['columns'])) {
                throw new InvalidArgumentException("Tab \"{$tab['label']}\" cannot combine 'body' with 'children'/'columns'.");
            }

            // The schema requires tabs[].body and the client dereferences it
            // unconditionally, so an excluded body becomes an empty container
            // rather than null. The tab stays: a vanished tab reads as a DSL
            // mistake, an empty one reads as the permission it is.
            return ChildInclusion::includes($tab['body'])
                ? $tab['body']
                : (new self)->stack([]);
        }
        if (! isset($tab['children'])) {
            throw new InvalidArgumentException("Tab \"{$tab['label']}\" needs either 'body' or 'children'.");
        }
        if (isset($tab['columns'])) {
            return (new self)->grid(['cols' => $tab['columns']], $tab['children']);
        }

        return (new self)->stack($tab['children']);
    }

    // -------------------------------------------------------------------------
    // Chrome blocks
    // -------------------------------------------------------------------------
    // Option-less by design: the client reads their data from shared props
    // (nav, auth user, locales, brand). Used by Chrome trees; pages may embed
    // them too, but the shell is their home.

    /** Sidebar navigation groups built from the panel pages. */
    public function navMenu(): Node
    {
        return new Node('navMenu');
    }

    /**
     * Profile dropdown: user identity, custom items, locale, logout.
     * Pass ['locales' => false] to hide the built-in language section
     * when the panel offers locale switching elsewhere.
     *
     * @param  array<string, mixed>  $opts
     */
    public function userMenu(array $opts = []): Node
    {
        return new Node('userMenu', $opts);
    }

    /** Panel brand text (falls back to the nav.title translation). */
    public function logo(): Node
    {
        return new Node('logo');
    }

    /**
     * Standalone UI-locale switcher; hidden when the panel has one locale.
     *
     * @param  'buttons'|'dropdown'|null  $variant  'buttons' (default) shows a
     *                                              button per locale; 'dropdown' collapses them into a single menu.
     */
    public function localeSwitcher(?string $variant = null): Node
    {
        return new Node('localeSwitcher', $variant !== null ? ['variant' => $variant] : []);
    }

    /** Flex spacer pushing the following siblings to the far edge. */
    public function spacer(): Node
    {
        return new Node('spacer');
    }

    /**
     * "Unsaved changes" indicator for the nearest enclosing form. Renders
     * nothing when that form is clean. $label overrides the default
     * translated text.
     */
    public function unsavedIndicator(?string $label = null): Node
    {
        return new Node('unsavedIndicator', $label !== null ? ['label' => $label] : []);
    }

    /** Header notifications bell: unread badge + polled dropdown list. */
    public function notifications(): Node
    {
        return new Node('notifications');
    }

    /** Standalone theme toggle; one click cycles light → dark → system. */
    public function themeToggle(): Node
    {
        return new Node('themeToggle');
    }

    // -------------------------------------------------------------------------
    // Data builders
    // -------------------------------------------------------------------------
    // Collectors are keyed by name, and the server resolves handlers (onSubmit,
    // action endpoints) by name. Two included entries of one kind under one
    // name fail the page build (PageNames::assertUnique()).

    /**
     * Registers the form under $name in this page's request-scoped registry,
     * so the HTTP layer can resolve it by name — names are unique per page
     * (see assertUniqueNames()).
     *
     * @param  list<mixed>  $children
     */
    public function form(string $name, array $children): FormBuilder
    {
        return $this->names->register('form', $name, new FormBuilder($name, $children));
    }

    /**
     * Registers the table under $name in this page's request-scoped registry,
     * so the HTTP layer can resolve it by name — names are unique per page
     * (see assertUniqueNames()).
     */
    public function table(string $name): TableBuilder
    {
        return $this->names->register('table', $name, new TableBuilder($name));
    }

    /**
     * Registers the stat under $label in this page's request-scoped registry,
     * so the HTTP layer can resolve it by name — labels are unique per page
     * (see assertUniqueNames()).
     */
    public function stat(string $label): Stat
    {
        return $this->names->register('stat', $label, Stat::make($label));
    }

    /** Generic row list — "Recently updated pages" style widget. */
    public function list(string $name): ListBuilder
    {
        return ListBuilder::make($name);
    }

    /** Fluent row for list()->items() — equivalent to the array form, which stays first-class. */
    public function listItem(string $title): ListItem
    {
        return new ListItem($title);
    }

    /**
     * Registers the chart under $name in this page's request-scoped registry,
     * so the HTTP layer can resolve it by name — names are unique per page
     * (see assertUniqueNames()). $type picks the client
     * chart component: 'line', 'bar', 'area', 'pie', or 'donut'. $opts keys:
     * 'title', 'description', 'height' (px), 'series' (list of
     * ['dataKey' => column, 'label'?, 'color'?]), 'xKey' (the x-axis column for
     * line/bar/area) or 'nameKey' (the slice-label column for pie/donut).
     * Static data goes in 'data' as a list of rows; ->query() replaces it.
     *
     * @param  array<string, mixed>  $opts
     */
    public function chart(string $name, string $type, array $opts = []): ChartBuilder
    {
        return $this->names->register('chart', $name, new ChartBuilder($name, $type, $opts));
    }

    /**
     * Registers the action under $name in this page's request-scoped registry,
     * so the HTTP layer can resolve it by name — names are unique per page
     * (see assertUniqueNames()).
     */
    public function action(string $name): ActionBuilder
    {
        return $this->names->register('action', $name, new ActionBuilder($name));
    }

    /**
     * Server-rendered region that reloads when the declared form fields change.
     * Must sit inside a form — its deps are that form's field values. See
     * LiveRegionBuilder for the render-closure contract.
     */
    public function liveRegion(string $name): LiveRegionBuilder
    {
        return new LiveRegionBuilder($name);
    }

    /**
     * Row of standalone action buttons, outside any form or table.
     *
     * @param  list<ActionBuilder>  $actions
     * @param  array{variant?: 'grid'}  $opts  'grid' lays the actions out as a
     *                                         responsive card grid instead of an inline row.
     */
    public function actionsRow(array $actions, array $opts = []): Node
    {
        $options = ['children' => $actions];
        if (isset($opts['variant'])) {
            $options['variant'] = self::normalizeRowVariant($opts['variant']);
        }

        return new Node('row', $options);
    }

    private static function normalizeRowVariant(mixed $variant): string
    {
        if ($variant !== 'grid') {
            throw new InvalidArgumentException(
                "Invalid actionsRow variant \"{$variant}\". Allowed: grid."
            );
        }

        return $variant;
    }

    // -------------------------------------------------------------------------
    // Collectors
    // -------------------------------------------------------------------------

    /** @return array<string, FormBuilder> */
    public function collectedForms(): array
    {
        /** @var array<string, FormBuilder> */
        return $this->names->resolved('form');
    }

    /** @return array<string, ActionBuilder> */
    public function collectedActions(): array
    {
        /** @var array<string, ActionBuilder> */
        return $this->names->resolved('action');
    }

    /** @return array<string, TableBuilder> */
    public function collectedTables(): array
    {
        /** @var array<string, TableBuilder> */
        return $this->names->resolved('table');
    }

    /** @return array<string, ChartBuilder> */
    public function collectedCharts(): array
    {
        /** @var array<string, ChartBuilder> */
        return $this->names->resolved('chart');
    }

    /** @return array<string, Stat> */
    public function collectedStats(): array
    {
        /** @var array<string, Stat> */
        return $this->names->resolved('stat');
    }

    // -------------------------------------------------------------------------
    // Endpoint resolution
    // -------------------------------------------------------------------------

    /**
     * Builders register before any serialization decision, so a when(false)
     * entity is still in the collector map — the verdict gates the lookup or
     * its endpoint keeps serving what the user never received. Reachability
     * only: which closure a given endpoint needs stays with its controller.
     */
    public function reachableTable(string $name): ?TableBuilder
    {
        return $this->reachableAs('table', $name, TableBuilder::class);
    }

    /**
     * Every included table of the page.
     *
     * @return list<TableBuilder>
     */
    public function reachableTables(): array
    {
        $tables = [];
        foreach (array_keys($this->names->resolved('table')) as $name) {
            $table = $this->reachableTable((string) $name);
            if ($table !== null) {
                $tables[] = $table;
            }
        }

        return $tables;
    }

    public function reachableForm(string $name): ?FormBuilder
    {
        return $this->reachableAs('form', $name, FormBuilder::class);
    }

    public function reachableChart(string $name): ?ChartBuilder
    {
        return $this->reachableAs('chart', $name, ChartBuilder::class);
    }

    public function reachableStat(string $name): ?Stat
    {
        return $this->reachableAs('stat', $name, Stat::class);
    }

    /** Actions add a second rule: ->authorize() against the Gate, as on the wire. */
    public function reachableAction(string $name): ?ActionBuilder
    {
        $action = $this->reachableAs('action', $name, ActionBuilder::class);

        return $action?->isAuthorized() === true ? $action : null;
    }

    /**
     * Fail the page build when two included entries of one kind share a name;
     * ResolvedPage calls it once view() and headerActions() have run.
     *
     * @throws \LogicException
     */
    public function assertUniqueNames(): void
    {
        $this->names->assertUnique();
    }

    /**
     * @template TEntity of object
     *
     * @param  class-string<TEntity>  $class
     * @return TEntity|null
     */
    private function reachableAs(string $kind, string $name, string $class): ?object
    {
        $entity = $this->names->reachable($kind, $name);

        return $entity instanceof $class ? $entity : null;
    }

    /**
     * Find a Select field with a creatable closure by name, walking all registered forms.
     */
    public function findCreatableSelect(string $fieldName): ?Select
    {
        return $this->searchIncludedForms(
            static fn (FormBuilder $form): ?Select => $form->findCreatableSelect($fieldName),
        );
    }

    /**
     * Find a Select field with a query closure by name, walking all registered forms.
     */
    public function findQueryableSelect(string $fieldName): ?Select
    {
        return $this->searchIncludedForms(
            static fn (FormBuilder $form): ?Select => $form->findQueryableSelect($fieldName),
        );
    }

    /**
     * Find a Daterange field with a disabledRanges closure by name, walking all registered forms.
     */
    public function findDaterangeField(string $fieldName): ?Daterange
    {
        return $this->searchIncludedForms(
            static fn (FormBuilder $form): ?Daterange => $form->findDaterangeField($fieldName),
        );
    }

    /**
     * Find a Relation field with a query closure by name, walking all registered forms.
     */
    public function findRelationField(string $fieldName): ?Relation
    {
        return $this->searchIncludedForms(
            static fn (FormBuilder $form): ?Relation => $form->findRelationField($fieldName),
        );
    }

    /**
     * Find an Upload field by name, walking all registered forms.
     */
    public function findUploadField(string $fieldName): ?Upload
    {
        return $this->searchIncludedForms(
            static fn (FormBuilder $form): ?Upload => $form->findUploadField($fieldName),
        );
    }

    /**
     * Find the embed of $kind declared by richtext field $fieldName, walking all registered forms.
     */
    public function findEmbed(string $fieldName, string $kind): ?Embed
    {
        return $this->searchIncludedForms(
            static fn (FormBuilder $form): ?Embed => $form->findEmbed($fieldName, $kind),
        );
    }

    /**
     * Find a liveRegion by name, walking all registered forms.
     */
    public function findLiveRegion(string $regionName): ?LiveRegionBuilder
    {
        foreach ($this->collectedForms() as $form) {
            if (! $form->isIncluded()) {
                continue;
            }
            $found = $form->findLiveRegion($regionName);
            if ($found !== null) {
                return $found;
            }
        }

        return null;
    }

    /**
     * First non-null hit across the forms that exist. Forms register at
     * construction time, before any serialization decision, so a when(false)
     * form is still in collectedForms() — its own verdict has to gate the descent
     * or the field endpoints (upload, select options/create, relation search)
     * keep serving data for a form the user never received.
     *
     * @template TFound of object
     *
     * @param  callable(FormBuilder): ?TFound  $search
     * @return TFound|null
     */
    private function searchIncludedForms(callable $search): ?object
    {
        foreach ($this->collectedForms() as $form) {
            if (! $form->isIncluded()) {
                continue;
            }
            $found = $search($form);
            if ($found !== null) {
                return $found;
            }
        }

        return null;
    }

    // -------------------------------------------------------------------------
    // Internals
    // -------------------------------------------------------------------------

    /** @param  array<string, mixed>  $opts */
    private static function validateColumnPlacement(array $opts): void
    {
        foreach (['colSpan', 'colStart'] as $key) {
            if (isset($opts[$key])) {
                ColumnsValidator::validate($opts[$key], $key);
            }
        }
    }

    /** @param  list<mixed>  $children @param  array<string, mixed>  $opts */
    private static function layout(string $kind, array $children, array $opts): Node
    {
        [$options, $meta] = Meta::split($opts);

        return new Node($kind, [...$options, 'children' => $children], null, $meta);
    }

    /**
     * Returns the mutable kind→class map, bootstrapping the built-in entries
     * on first call.
     *
     * @return array<string, class-string<Field>>
     */
    private static function &kindMap(): array
    {
        if (self::$kindMap === []) {
            self::$kindMap = [
                'text' => Text::class,
                'textarea' => Textarea::class,
                'password' => Password::class,
                'otp' => Otp::class,
                'number' => Number::class,
                'date' => Date::class,
                'datetime' => Datetime::class,
                'boolean' => Boolean::class,
                'select' => Select::class,
                'radio' => Radio::class,
                'tags' => Tags::class,
                'in' => InFilter::class,
                'checkbox' => Checkbox::class,
                'colorpicker' => Colorpicker::class,
                'keyvalue' => Keyvalue::class,
                'slug' => Slug::class,
                'upload' => Upload::class,
                'media' => MediaPicker::class,
                'relation' => Relation::class,
                'repeater' => Repeater::class,
                'richtext' => Richtext::class,
                'daterange' => Daterange::class,
                'checkboxlist' => CheckboxList::class,
                'togglebuttons' => ToggleButtons::class,
                'slider' => Slider::class,
                'time' => Time::class,
            ];
        }

        return self::$kindMap;
    }
}
