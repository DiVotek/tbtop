# Authoring Admin Pages

> Part of the AI authoring guide. Start at [./README.md](./README.md).

This reference covers the PHP-DSL side of building admin pages: the `Page` base class,
the `S` builder catalog, every builder's public API, the closed effect set, and the
action handler context. Field details live in [./fields.md](./fields.md). HTTP transport,
the contract pipeline, and endpoint wiring live in [./wiring.md](./wiring.md). Composed
patterns (relation managers, soft-delete) live in [./recipes.md](./recipes.md).

---

## Where does code go — decision tree for agents

This is a **two-language stack**: PHP authors the page, React renders it, Laravel runs the
backend. The single most expensive mistake is putting logic on the wrong side. Place every
line **before** you write it, against these three zones:

| Zone | Owns | You touch it for |
|---|---|---|
| **PHP DSL** (`Admin/Pages/`) | Page *composition* — which fields, tables, actions, layout | A new page, form, table, action, filter, column |
| **React client** (`packages/client/src/`) | *Rendering & interactivity* — how the JSON draws on screen | A new field *kind*'s component, a custom block renderer |
| **Plain Laravel** (the consumer app) | The *backend* — security, persistence, jobs, auth, DB | Validation, queues, notifications, migrations, money casts, auth methods |

Walk the tree top-down; stop at the first match:

1. **Is it a DB write, a job, a notification, an auth method?** → Plain Laravel. Never the
   client. PHP is the security boundary. (Validation *rules* are declared on DSL fields via
   `->rules()` / the fluent helpers and serialized server-side; the *enforcement* is Laravel —
   the client mirror is on-blur UX only, never trusted.)
2. **Is it a brand-new *field type* (a kind the inventory doesn't list)?** → All three at
   once: a PHP builder + a React component + a schema entry, same change. Two of three is a
   broken wire. See [./fields.md](./fields.md) and [./wiring.md](./wiring.md).
3. **Is it how something *looks or behaves* on screen** (a new renderer, a `custom` action
   handler)? → The React client (or `->custom()` on an action for app-specific JS).
4. **Otherwise — a page, form, table, action built from existing parts?** → PHP DSL. This is
   the common case; the demo's `Admin/Pages/` is your corpus.

If the table can't place it, **ask** — a misplaced responsibility is the costliest error on
this stack.

### Worked mis-placements (do NOT do these)

**Mis-placement 1 — validation in client zod.** *"I'll enforce `max:200` on the title in
the React component's zod schema."* **Wrong.** The client zod is **on-blur UX only and never
trusted** — a request can skip the client entirely. Validation is *always* a Laravel rule on
the PHP field: `$s->text('title')->required()->rules('max:200')`
(`Concerns/PostFormFields.php`). The zod mirror is generated *from* the PHP rules, not the
other way around.

**Mis-placement 2 — inventing a new effect to navigate.** *"I need the form to redirect
after save, so I'll add a `goTo` effect to `Effects`."* **Wrong.** The effect set is
**closed** (`notify/redirect/refreshTable/resetForm/closeModal/haltModal/copyToClipboard/setFormData`). Redirect already exists —
return `Effects::make()->redirect($url)`, or return a string from `onSubmit`. Adding an
effect kind edits the package for something the contract already covers.

**Mis-placement 3 — a soft-delete macro hand-rolled in the DSL.** *"I'll write the trashed
filter, restore action, and scoping inline on every index page."* **Wrong by default.** The
backend behavior (the `SoftDeletes` trait, the scoping) is plain Laravel on the *model*; the
table affordance is a one-call macro: `->softDeletes($s, Post::class)`
(`SoftDeletesDemoPage.php`). Re-deriving it per page is reinventing what the framework
ships.

This decision tree expands the placement table in the repo's `CLAUDE.md`; when in doubt,
that table is the contributor-facing source.

---

## Panel and Chrome — the bootstrap

A panel is one class extending `Tbtop\Admin\Panels\Panel` and registered in
`config('tbtop-admin.panels')`. The shell (header/sidebar/footer) is a second, optional
class extending `Tbtop\Admin\Panels\Chrome`. Full method lists:
[api/panel.md](./api/panel.md).

```php
use Tbtop\Admin\CommandPalette\{Command, CommandPaletteConfig};
use Tbtop\Admin\Panels\{Panel, PanelConfig};

class AdminPanel extends Panel
{
    public function configure(PanelConfig $panel): PanelConfig
    {
        return $panel
            ->id('admin')->prefix('admin')->guard('web')
            ->pages([DashboardPage::class, PostsIndexPage::class])
            ->locales(['en', 'uk'])
            ->defaultThemeMode('dark')
            ->chrome(AdminChrome::class)
            ->commandPalette(fn (CommandPaletteConfig $palette) => $palette->commands([
                Command::make('New post')->url('/admin/posts/new'),
            ]));
    }
}
```

### Discovering host pages

Opt in per panel with an existing directory and its Composer-autoloadable namespace:

```php
$panel
    ->discoverPages(
        in: app_path('Admin/Pages'),
        for: 'App\\Admin\\Pages',
    )
    ->pages([DashboardPage::class, MediaLibraryPage::class]);
```

Discovery recursively registers concrete `Page` subclasses whose filename and namespace
match their relative path. Repeat `discoverPages()` for additional roots. Missing directories
throw; unrelated classes and abstract pages are ignored. Nothing scans the whole application
unless you explicitly configure that scope.

Manual pages come first; discovered classes follow in alphabetical fully qualified class-name
order, with duplicates removed. `pages()` replaces only the manual list, regardless of its
position relative to `discoverPages()`. Keep the dashboard first in `pages()` to retain the
panel-root redirect: absent a page owning the root, the first static page path is the destination.
Every panel rejects duplicate slugs and identical normalized paths, because a slug names the
page's routes. The default slug is the kebab-cased class basename, so two pages with the same
class name from different packages collide: override `slug()` on one of them. Distinct
parameterized patterns can still overlap: order those pages explicitly in `pages()`.

To exclude a concrete page from discovery, override `public static function isDiscovered(): bool`
and return `false`. Explicit `pages()` registration still includes it. `nav() === null` only hides
navigation; detail/edit pages and public auth pages still need routes. Existing gates and
page middleware overrides apply unchanged, including to each page's endpoint cluster.

For production, cache the discovered class index **before** caching routes:

```sh
php artisan tbtop:cache-pages
php artisan route:cache
```

The index lives in `bootstrap/cache/tbtop-pages.php`, serves both HTTP and console consumers,
and contains only discovered class names keyed by discovery roots. Roots inside the application
are keyed relative to its base path, so an index built in one release directory still applies
after an atomic-symlink deploy swaps the release path. Manual registrations,
authorization, and page output remain live. Rebuild after adding, moving, removing, or changing
the discovery eligibility of a page. An unindexed set of roots scans normally. Index publication
is atomic; a failed rebuild leaves the previous index intact. An index naming a class that no
longer exists is ignored and rescanned, so deleting a page without rebuilding degrades to a scan
rather than breaking every reader of the panel registry — including other packages that register
routes from it. Restart long-lived application workers after deployment to discard in-memory
page lists.

To return to uncached development:

```sh
php artisan tbtop:clear-cached-pages
php artisan route:clear
```

These commands are explicit; Laravel's `optimize` / `optimize:clear` do not manage this index.

```php
use Tbtop\Admin\Dsl\{Node, S};
use Tbtop\Admin\Panels\Chrome;

class AdminChrome extends Chrome
{
    // Stock header is [$s->userMenu()]; stock sidebar is [$s->logo(), $s->navMenu()].
    protected function headerItems(S $s): array
    {
        return [$s->notifications(), $s->themeToggle(), ...parent::headerItems($s)];
    }

    public function footer(S $s): ?Node
    {
        return $s->row([$s->displayText('© Acme')->variant('muted')]);
    }
}
```

Override `headerItems()`/`sidebarItems()` to add to the stock shell; override
`header()`/`sidebar()`/`footer()` to replace an area. The reference implementation is
`apps/demo/app/Admin/{AdminPanel,DemoChrome}.php`. Several panels = several `Panel`
classes in the config list, each with its own `id()`/`prefix()`.

## The Page class

Every admin page extends `Tbtop\Admin\Pages\Page`. Two methods are abstract; the rest
are overridable hooks with sensible defaults.

| Method | Signature | Must override? | Meaning |
|---|---|---|---|
| `path()` | `static path(): string` | Yes | Laravel route URI relative to the admin prefix, e.g. `'posts/{post}/edit'` |
| `view()` | `view(S $s): Node` | Yes | Returns the root `Node` tree the client renders |
| `slug()` | `static slug(): string` | No | Stable identifier used in action/form endpoint URLs. Defaults to kebab-cased class basename |
| `title()` | `title(): string` | No | Page heading. Defaults to the headline-cased class basename without its `Page` suffix (`UsersPage` → "Users") |
| `subtitle()` | `subtitle(): ?string` | No | Muted line under the heading; `null` renders nothing |
| `headerActions()` | `headerActions(S $s): array` | No | Actions rendered in the page header, beside the title |
| `middleware()` | `static middleware(PanelConfig $panel): ?list<string>` | No | Replaces the panel's auth/app middleware for this page **and its whole endpoint cluster** (forms, actions, tables, data). The mechanism for a **public** page inside an authenticated panel: return `['web']` to skip `auth:{guard}` — panel binding, locale and the tbtop share still apply. The host's Inertia middleware (`HandleInertiaRequests`) still applies only when it sits in the `web` group; a host that lists it in the panel's `->middleware([...])` must list it here too. Without it the page gets no validation errors or Inertia shared props (a failed sign-in shows no message), and the next visit to a panel page reloads the whole page on the asset-version mismatch. Spread `$panel->authStack()` to add rather than replace. `null` inherits. Access rules go in `can()`, not here: page middleware does not run for MCP calls |
| `nav()` | `static nav(): ?array` | No | Nav placement: `['group' => '...', 'label' => '...', 'order' => 0, 'parent' => OtherPage::class]`, or `null` to hide from nav. Omit `group` to list the page ungrouped (no heading, no indent). `parent` nests this page under another page's nav item; `section` places it under a heading declared by `NavGroup::sections()` — see [./recipes.md](./recipes.md#recipe-9--navigation-configuration) |
| `can()` | `static can(): string\|array\|null` | No | Gate required to view this page: an ability name, or `[ability, Model::class]` to check a model policy (e.g. `['viewAny', Post::class]`). `null` = no gate (any authenticated user) |
| `url()` | `static url(array $parameters = [], ?string $panel = null): string` | — | The page's relative URL, e.g. `EditPage::url(['post' => $post])` → `/admin/posts/5/edit`. Resolves `$panel`, else the current request's panel, else the only panel that serves the page; throws when it is in several and none applies. Use it instead of hard-coding the panel prefix |
| `breadcrumbs()` | `breadcrumbs(): array\|\Closure\|null` | No | Override breadcrumbs. Return `[['label' => '...', 'url' => '...']]`, a closure receiving the page instance, or `null` to auto-build from the nav tree |
| `layout()` | `layout(): string` | No | Shell layout: `'admin'` (sidebar + header, the default) or `'center'` (chrome-less, content centered) |

Example nav registration (from `apps/demo/app/Admin/Pages/PostsIndexPage.php`):

```php
public static function nav(): ?array
{
    return ['group' => 'Content', 'label' => 'Posts', 'order' => 1];
}
```

Nested nav registration — `parent` points at another `nav()`-eligible page class in the
same panel (from `apps/demo/app/Admin/Pages/SettingsGeneralPage.php`):

```php
public static function nav(): ?array
{
    return ['group' => 'System', 'label' => 'General', 'order' => 1, 'parent' => SettingsPage::class];
}
```

Gate guard (from `apps/demo/app/Admin/Pages/DashboardPage.php`):

```php
public static function can(): ?string
{
    return 'view-dashboard';
}
```

Policy guard — the class reaches the policy's `viewAny(User $user)`:

```php
/** @return array{0: string, 1: class-string} */
public static function can(): array
{
    return ['viewAny', Post::class];
}
```

A page-level gate has no record. Check per-record abilities (`update`, `delete`) with
`Gate::authorize('update', $record)` where the record is loaded, as
`make:tbtop-resource --policy` generates.

---

## The `S` builder catalog

The `S` instance is injected into every `view(S $s)` call. It is also the field factory —
but field details are in [./fields.md](./fields.md); only the factory names are listed here.

### Layout blocks

Each layout block accepts children and optional option arrays, and returns a `Node`.

| Method | Signature | Purpose |
|---|---|---|
| `stack` | `stack(array $children, array $opts = []): Node` | Vertical stack of children |
| `row` | `row(array $children, array $opts = []): Node` | Horizontal row of children |
| `flex` | `flex(array $children, string $direction = 'row', ?string $justify = null, ?string $align = null, ?int $gap = null, bool $wrap = false, ?string $variant = null, ?string $class = null): Node` | Flex container with explicit direction (`'row'`\|`'col'`), justify, align, gap, wrap, an optional `'card'` variant, and an escape-hatch `class` |
| `grid` | `grid(array $opts, array $children): Node` | Grid layout; `$opts['cols']` is an int (1-8, back-compat: single column below `md`) or a breakpoint object `{sm?, md?, lg?, xl?}` (each 1-8); `$opts['gap']` is 0-12 (default 4); `$opts['class']` is an escape-hatch |
| `section` | `section(array $opts, array $children): Node` | Titled card section; `$opts` carries `'title'`, `'description'` (muted text under the title), `'icon'` (string name or `{name, position}`), `'aside'` (a child node rendered as a right-side column on wide screens), `'collapsible'`/`'collapsed'` (bool, chevron toggle), `'columns'` (int or breakpoint object — lays children out in a grid instead of a stack), `'actions'` (list of `ActionBuilder` — right-aligned buttons in the header row), `'url'` + `'openUrlInNewTab'` (the whole section as one link), `'variant'` (`'card'`\|`'plain'`), `'class'` (escape-hatch), plus `colSpan`/`colStart` and the meta keys |
| `collapsible` | `collapsible(array $opts, array $children): Node` | Section with a chevron toggle; `$opts` must include `'label'`; `'collapsed'` defaults to `false` |
| `aside` | `aside(array $children, array $opts = []): Node` | Fixed-width (`w-80`) right column that does not shrink. Inside a `row()` below `md` the row stacks and the aside goes full width under the main column, which otherwise takes the free width. It does **not** stick on scroll — pass `'class' => 'sticky top-4'` via `$opts` if you want that |

A section's `'aside'` is a persistent context slot: when a `section` sets both
`'aside'` and `'collapsible'`, collapsing hides only the main body — the aside stays visible.
The default, `'card'`, and `'plain'` variants share the same header behavior: description,
icon, actions, chevron, keyboard toggle, and initial `'collapsed'` state all remain available;
the variant changes visual chrome only.

**Header actions vs aside.** `'actions'` is the header-row slot for buttons: any
`ActionBuilder` (`url()`, `handle()`, `modal()`…), right-aligned where the title sits. A
section with `'actions'` and no `'title'` still renders a header row. Entries go through
the usual `when()`/`authorize()` filtering; an empty list after filtering is dropped from
the wire. A `handle($fn, needs: ['form'])` header action inside a `form` receives that form's
validated payload, like any action nested in the form. `'aside'` is a different thing — the
body's side column for context content; put interactive actions in `'actions'`, not in
`'aside'`. Both may be set.

```php
$s->section([
    'title' => 'Pages',
    'actions' => [
        $s->action('open')->label('Open pages')->url('/admin/pages')->link(),
        $s->action('export')->label('Export')->handle(fn () => Effects::make()->notify('Queued')),
    ],
], $children);
```

**A linked section.** `'url' => '/admin/orders'` makes the whole section one link, like a
linked `Stat`: a same-origin path is an Inertia visit, an off-origin URL or `mailto:` a
native navigation, and `'openUrlInNewTab' => true` opens it in a new tab (no effect without
`'url'`). `'url'` must be a non-empty string and `'openUrlInNewTab'` a bool, or `section()`
throws. Meant for informational cards: anything interactive inside a linked section —
header `'actions'`, a `'collapsible'` toggle, fields, tables — sits inside the link, so a
click on it also navigates. Nested interactive content inside a link is standard HTML
behavior and is not guarded; keep linked sections read-only.

**Removed `'action'`.** The old `'action' => ['label' => …, 'url' => …]` option was removed
in 0.10 and now throws; write `'actions' => [$s->action(...)->url(...)->link()]`.

`->columnSpan(int|array $span)` / `->columnStart(int|array $start)` are fluent
methods on `Field` only (same int-or-breakpoint-object shape, 1-8) — `Node`
(what layout blocks like `section`/`stack`/`grid` return) has no such methods.
A layout block placed as a grid/section child instead passes `colSpan`/`colStart`
directly as keys in its own `$opts`, e.g. `$s->stack($children, ['colSpan' => 2])`
— the renderer applies grid placement generically from any node's options, field
or not.

#### Custom classes — the `class` escape hatch

`stack`/`row`/`flex`/`grid`/`section`/`aside` all accept a `class` option (a plain string of
Tailwind utility classes) that the client merges onto that block's own root element —
`$s->stack($children, ['class' => 'mt-8'])`, `$s->grid(['cols' => 3, 'class' => '...'], $children)`,
`$s->section(['title' => '...', 'class' => '...'], $children)`. `flex` takes it as a trailing
named parameter instead, since it already has named options: `$s->flex($children, variant: 'card', class: 'mt-2')`.

**Reach for a real option first.** `stack`/`row` accept `gap` (the 0-12 Tailwind scale) and
`colSpan`/`colStart` for grid placement, so `['gap' => 6]` beats `['class' => 'gap-6']` — it
survives a Tailwind content-scan miss and reads as intent. Every layout block also accepts
the meta keys (`id`, `hidden`, `disabled`, `hiddenIf`, `disabledIf`) directly in `$opts`.
Passing an unknown key throws rather than shipping silently.

This is a plain merge onto the existing root (via `cn()`, so a conflicting utility in `class`
wins over the block's own default) — it never adds a wrapper `<div>`, so it's safe on `flex`/`grid`
parents where an extra wrapper would break child layout.

**Warning:** classes passed through `class` must already appear verbatim somewhere in the
consumer app's Tailwind content scan (a literal string in PHP, a component, a safelist entry —
anywhere Tailwind's scanner sees the exact class name). Tailwind only emits CSS for classes it
sees as source text; a class assembled dynamically or living only in a PHP string that Tailwind
never scans will silently produce no styles. Prefer classes that already exist elsewhere in the
app's compiled output.

#### `flex` — `variant: 'card'`

`$s->flex($children, variant: 'card')` renders a compact bordered toolbar strip — the root
gets `rounded-md border bg-card px-3 py-2` in addition to its normal flex classes. Useful for a
row of controls (filters, quick actions) that reads as a distinct strip rather than bare
inline flex. `variant` only accepts `'card'` today; anything else throws
`InvalidArgumentException`. Combine with `class` for one-off tweaks — `class` classes are
merged after the variant's classes, so they win on conflicts.

#### `grid` — `gap`

`$s->grid(['cols' => 3, 'gap' => 6], $children)` sets the grid's row/column gap on the
0-12 Tailwind `gap-N` scale (same range and validation as `flex`'s `gap`). Omitting it keeps
the existing default of `4`.

#### `section` — `variant: 'card'` body padding

A `variant: 'card'` section's body is padded (`px-4 pb-4`, plus `pt-3` when the card has a
header — a title, description, icon, or an `action` — or `pt-4` when it doesn't) so fields sit clear of the card's
border instead of touching it, matching the header row's own `px-4 py-3` rhythm.

**Exception — a table child stays frameless.** If a `section(['variant' => 'card'], ...)`'s
direct children include a `table` node, the body renders with no padding at all: the table
draws its own border and row dividers, and padding would double-frame it (border-inside-border,
a visible gutter around the table's own edge). This is judged from **direct** children only —
a table nested one layout level deeper (inside a `stack`/`grid` wrapped in the section) still
gets the padded treatment, matching how the frameless carve-out already reads for
`SectionFramelessContext` (`packages/client/src/render/sectionChrome.ts`) elsewhere in the
render tree. In practice, put a table straight in a card section's children if you want the
frameless look; wrap it in something else if you want the card's own padding around it.

#### `unsavedIndicator` — "unsaved changes" hint for the nearest form

`$s->unsavedIndicator(?string $label = null)` is a chrome-style leaf node, same shape as
`spacer()`: it reads its state from context rather than page data. It looks up the nearest
enclosing form and renders nothing while that form is clean. Once the form is dirty it shows a
compact amber-dot indicator with `$label` (defaults to the translated `form.unsaved` string).
Saving the form (which calls `ctx.form.reset()` client-side) clears dirty state and the
indicator disappears again. Outside any form it renders nothing.

Typical placement is a form's own status bar, next to the Save button:

```php
$s->flex([$badge, $s->unsavedIndicator(), $s->spacer(), $save], variant: 'card')
```

### Display blocks

| Method | Signature | Purpose |
|---|---|---|
| `displayText` | `displayText(string $content): TextBlock` | Static text; call `->variant('heading'\|'subheading'\|'body'\|'muted')` on the result |
| `displayHtml` | `displayHtml(string $rawHtml): HtmlBlock` | HTML, sanitized by default; `->trusted()` passes it through unchanged |
| `markdown` | `markdown(string $content): MarkdownBlock` | Converts markdown server-side; call `->allowHtml()` only for trusted content |
| `displayDivider` | `displayDivider(): Node` | Horizontal rule |
| `displayAlert` | `displayAlert(string $message): AlertBlock` | Alert box; chain `->title(string)` and `->color(Color\|string)` on the result; takes node meta, e.g. `->hiddenIf('status', '!=', 'scheduled')` |
| `displayValue` | `displayValue(mixed $value): DisplayValueBlock` | Read-only single value; chain a kind-sugar (`->badge`/`->boolean`/`->icon`/`->money`/`->date`/`->datetime`/`->number`), mirroring table `Column` |
| `displayImage` | `displayImage(string $src): DisplayImageBlock` | Full-size image (`->alt()`/`->caption()`) or a file-download link (`->asLink()`); author passes the URL |
| `displayRichtext` | `displayRichtext(array $state): DisplayRichtextBlock` | Read-only render of a stored Lexical `SerializedEditorState` map |
| `displayKeyValue` | `displayKeyValue(array $map): DisplayKeyValueBlock` | `<dl>` map render of key/value pairs |
| `tabs` | `tabs(array $tabs, array $opts = []): Node` | Tab container; each tab is `['label' => '...', 'body' => ...]`; add `'active' => true` to open a tab other than the first (last flagged wins) |
| `actionGroup` | `actionGroup(string $label, array $actions, ?string $as = null): Node` | Button group or dropdown; `$as` is `'buttons'`\|`'dropdown'` (default `'buttons'`) |
| `dropdown` | `dropdown(string $label, array $actions): Node` | Sugar for `actionGroup(..., 'dropdown')` — always a menu, even for one action |

> **The display-value family is the read-only detail story** (the old "infolist" gap).
> The author holds the record and passes each value to a block directly — there is no
> field-binding layer. `RecordDetailPage` in the demo is the worked example.
> `displayValue` shares its date/datetime/number/money formatting with the table column
> projection via `Tbtop\Admin\Http\KindFormat`: those four bake the formatted string into
> `options.value` server-side; `badge`/`boolean`/`icon` emit the raw value + their
> color/icon meta and the client renders them (the same split the table uses).

### Chrome blocks

These are used in shell/layout trees, not normally in page views. They read their data
from shared Inertia props.

| Method | Purpose |
|---|---|
| `navMenu()` | Sidebar navigation groups |
| `userMenu(array $opts = [])` | Profile dropdown (identity, theme, locale, logout); `['locales' => false]` drops the locale row |
| `logo()` | Panel brand: the `brandLogo()` image, else the `brand()` name |
| `localeSwitcher(?string $variant = null)` | UI-locale switcher; hidden when the panel has one locale. `'dropdown'` renders it as a menu instead of buttons |
| `notifications()` | Notification bell — unread count, list, mark-read. Backed by the notification endpoints; polling interval from `PanelConfig::notificationsPolling()` |
| `themeToggle()` | Light/dark/system toggle. Renders nothing when the panel sets `darkMode(false)` |
| `spacer()` | Flex spacer pushing siblings to the far edge |
| `unsavedIndicator(?string $label = null)` | "Unsaved changes" hint for the nearest enclosing form; renders nothing while that form is clean |

### Data builders

| Method | Signature | Purpose |
|---|---|---|
| `form` | `form(string $name, array $children): FormBuilder` | Creates and registers a form |
| `table` | `table(string $name): TableBuilder` | Creates and registers a table |
| `action` | `action(string $name): ActionBuilder` | Creates and registers an action |
| `stat` | `stat(string $label): Stat` | KPI stat card |
| `chart` | `chart(string $name, string $type, array $opts = []): ChartBuilder` | Creates and registers a chart |
| `list` | `list(string $name): ListBuilder` | Server-rendered list block — `->items(fn)` returns the rows |
| `listItem` | `listItem(string $title): ListItem` | Fluent list row for `->items(fn)` — equivalent to the array form |
| `liveRegion` | `liveRegion(string $name): LiveRegionBuilder` | Display content re-rendered server-side when a form field changes (see below) |
| `actionsRow` | `actionsRow(array $actions, array $opts = []): Node` | Wraps a list of `ActionBuilder` instances in a `row` node |

#### `list` rows — arrays or `listItem()`

`->items(fn)` returns rows in either form, mixed freely; both serialize to the same item:

```php
$s->list('recent')->items(fn () => [
    ['title' => 'Post 1', 'meta' => '2h', 'url' => '/admin/posts/1', 'openUrlInNewTab' => true],
    $s->listItem('Post 2')->meta('5h')->color('success')->url('/admin/posts/2')->openUrlInNewTab(),
]);
```

`'title'` is required, `'color'` is one of `success`/`warning`/`danger`/`muted` (checked at
serialization for both forms), and `'openUrlInNewTab'` is a bool with no effect without
`'url'`. Links follow the usual rule: a same-origin path is an Inertia visit, an off-origin
URL a native navigation. Arrays suit rows mapped from a query; `listItem()` reads better for
hand-written rows. **Unknown array keys are silently ignored** — a mistyped
`'newTab'` (the wire key, not the authoring key) does nothing.

#### `liveRegion` — server-rendered content that reacts to form input

The escape hatch for "this part of the page depends on what the user just typed", without
writing any client code:

```php
$s->liveRegion('total')
    ->dependsOn(['quantity', 'unit_price'])
    ->render(fn (array $deps) => $s->displayValue(
        (int) ($deps['quantity'] ?? 0) * (int) ($deps['unit_price'] ?? 0)
    )->money('USD')),
```

On every change to a declared dependency the client POSTs the current values to the
live-region endpoint, the closure re-runs server-side, and the returned nodes replace the
region's content.

**Constraints worth knowing:**

- **Display nodes only** — no form fields. A field here would mean a dynamic form schema
  (validation, dirty tracking, names), which forms do not support.
- **The closure must be pure** over `$deps` plus captured scope: it runs once at page
  assembly (seeding `options.initial`) and again on every endpoint request.
- **Actions inside a region must be deps-stable.** Handlers resolve by name at dispatch
  time using the *initial* deps, so a re-render may vary an action's **visibility** but
  never whether the node exists at all.
- **`when()` is the access boundary, not `hiddenIf()`.** `hiddenIf()` only hides the region
  client-side and leaves the endpoint reachable; `when(false)` drops it and the endpoint
  answers 404.
- **Deps are filtered to the `dependsOn()` list** and arrive as strings.
- **One round-trip per change.** For pure client-side math (no server rules, no DB), a
  form-aware custom block is cheaper — see
  [Recipe 10](./recipes.md#recipe-10--form-aware-custom-block-live-client-side-computation).
- **Repeater rows cannot be dependencies yet** (collection deps are a backlog item). A
  total that must follow line items as the user types is therefore a Recipe 10 job, not a
  `liveRegion`.

### Field factories

`S` exposes every built-in field as a magic method — `text`, `textarea`, `password`, `otp`,
`number`, `date`, `datetime`, `time`, `daterange`, `boolean`, `checkbox`, `checkboxlist`,
`radio`, `togglebuttons`, `slider`, `select`, `tags`, `colorpicker`, `keyvalue`, `slug`,
`upload`, `media`, `relation`, `repeater`, `richtext` — each taking a field name as its first
argument. Also available: `inFilter(string $name): InFilter`, a multi-value IN filter for
table filter bars (a concrete method, not magic dispatch).

Behavior and gotchas are in [./fields.md](./fields.md); the exhaustive per-field method list
is in [api/fields.md](./api/fields.md).

Custom field kinds can be registered with `S::register(string $kind, string $fieldClass)` —
the class must extend `Tbtop\Admin\Dsl\Fields\Field`, and a matching client renderer must
exist (see [./wiring.md](./wiring.md#client-extension-points)).

---

## Builders in depth

### FormBuilder

Returned by `$s->form(string $name, array $children)`.

| Method | Signature | Purpose |
|---|---|---|
| `record` | `record(array $record): self` | Pre-fills the form with initial data (lands in page props) |
| `onSubmit` | `onSubmit(Closure $handler): self` | Handler called on form submit; receives `ActionCtx` and returns `Effects` — or a URL string, which becomes a plain redirect (see [Effects vs server redirect vs string href](#effects-vs-server-redirect-vs-string-href--which-to-return)) |
| `guardUnsaved` | `guardUnsaved(bool $enabled): self` | Per-form override of the unsaved-changes navigation guard (panel default applies when not called) |
| `autosave` | `autosave(?string $action, int $idle = 10, int $max = 60): self` | Runs the page action `$action` in the background `$idle` s after the last change, at least every `$max` s while typing; off by default, `null` leaves it off for this render |

The `onSubmit` handler follows the same signature as action handlers — see **Action handler context** below.

#### Autosave

`->autosave('saveDraft')` names a page action that is rendered on the page (usually the
"Save draft" button): a server action that needs the form, usually `->withoutValidation()`. Go:
`.Autosave("saveDraft").AutosaveTiming(10, 60)`; Rust: `.autosave("saveDraft").autosave_timing(10, 60)`
(an empty name leaves it off); Node: `.autosave("saveDraft", { idle, max })`.

- The run is quiet: no reload, no toast, no redirect; focus, the open tab and text typed while it
  runs stay. Of the action's effects only `setFormData` on keys **no field renders** (a
  `lock_version` kept in the record) is applied — the answer can never overwrite what the user is
  typing. Every other effect is ignored, so one action can serve the button and autosave.
- A lost connection or 408/425/429/502/503/504 is retried with backoff (5 s, doubling, at most
  60 s). Any other refusal — 409 conflict, 403, 422, 500, a `haltModal` effect — stops autosave
  and shows its message once; it starts again once the form is clean (a manual save).
- Submit and every form action wait for a running autosave, merge what it wrote back (the new
  lock version) into their payload, and hold autosave until they finish.
- The `unsavedIndicator` block shows "Saving…" and then "Saved at 12:41". The tab-close warning
  is the unsaved-changes guard, which covers the seconds before the next autosave.
- To turn it off per record, pass `null` (Go/Rust: `""`): `->autosave($page->isDraft() ? 'saveDraft' : null)`.

```php
// from apps/demo/app/Admin/Pages/SettingsPage.php
$s->form('settings', [
    $s->section(['title' => 'Site'], [
        $s->text('site_name')->label('Site name')->required()->rules('max:200'),
    ]),
    $s->actionsRow([
        $s->action('save')->label('Save')->color('primary')
            ->keybinding('mod+s')->submit(),
    ]),
])
    ->record($settings->toArray())
    ->onSubmit(function (ActionCtx $ctx): Effects {
        Setting::firstOrCreate([])->update($ctx->form);

        return Effects::make()->notify('Saved');
    })
```

### TableBuilder

Returned by `$s->table(string $name)`.

> **Full method list: [api/tables.md](./api/tables.md)** — generated from source, always
> complete. This section covers only the parts that need explaining beyond a one-liner.

The shape of a table: `columns()` + `query()` are the minimum. Everything else is opt-in —
search (`searchable()`, `Column::individuallySearchable()`), filters (`filters()` +
`filtersIn()`, which accepts only `'modal'`, `'inline'` or `'aside'` and throws otherwise), tabs,
sorting, pagination, row/bulk/header actions, drag-reorder, grouping, inline-editable cells,
and the record-URL row link.

**Filter layouts** — `filtersIn()` picks one of three:

- `'modal'` (default): a Filters button opens a dialog; `filtersFormColumns()` and
  `filtersFormWidth()` shape it.
- `'inline'`: the fields sit in the toolbar row; `filtersFormColumns()` puts them on a grid.
- `'aside'`: a panel left of the table, stacked one field per row, with a Filters button in the
  toolbar that hides and shows it. The user's toggle is remembered per table in localStorage;
  `filtersCollapsed()` only sets the first-visit default. Below the `lg` breakpoint there is no
  room for the panel, so the button opens the same fields in a right-hand side sheet instead.
  `deferFilters()` adds the Done button at the bottom of the panel.

**Toolbar visibility** — three knobs that are easy to confuse:

- `toolbar(false)` hides the search input and the column-visibility dropdown as a pair;
  `searchInput(false)` / `columnToggle(false)` hide one each. **Filters, tabs and header
  actions still render** — they are not part of the toolbar for this purpose.
- `embedded(true)` is the stronger one: it drops the whole toolbar **including filters**,
  plus the pagination footer, for a table sitting inside a card next to other content.
  Rows, badges, `recordUrl` and `perPage` still apply.

**Yes / no / any on a boolean column** — `Radio::make('is_published')->ternary()->inline()`.
"Any" carries an empty value, so it is selected on first load, never narrows the query and
drops the filter from the URL; "Yes"/"No" map to `where(name, '1'|'0')`. Pass labels for a
non-English panel (`ternary('Alle', 'Ja', 'Nein')`). A `Boolean` filter is a switch: once
turned on and off it sends `false`, so use it only for an "only X" flag. For a yes/no that
is a condition rather than a column, add `filterUsing()` (it receives `'1'` or `'0'`).

**Active-filter chips** — every applied filter shows as a chip under the toolbar
(`Status: Published, Draft`), with a × that drops that one filter; two or more chips add a
"Clear filters" link that drops them all and keeps the search. There is no PHP API: the
chip text is the filter's `label()` plus its value — option labels for select/in/radio
(an async select resolves its label through `resolveUsing()`, like the control does),
formatted dates and ranges, and the label alone for a boolean that is on. With
`deferFilters()` a chip appears only after Apply, since pending edits don't narrow the rows
yet. An `embedded(true)` table shows no chips.

**Simple pagination** — `simplePagination()` drops the `count()` query, which is the slow
one on a large or heavily joined table. The page query reads `perPage + 1` rows: the extra
row only answers "is there a next page", and the response carries `hasMore` instead of
`total`. The footer shows previous / "Page N" / next and the per-page selector, with no
"1–25 of 1,000" range and no page numbers; it hides on a first page that has no next one.
Two things still count: a tab declared with `->count()` runs its own `count()` per request
(drop `count()` on those tabs if the point is to avoid counting), and nothing else changes —
search, filters, sort, tabs and URL state work the same. Cursor pagination is not offered.

```php
$s->table('events')
    ->paginate(50, [50, 100])
    ->simplePagination()
```

**What a row carries to the client** — an allowlist, never the full database row: the
record key (under its own name and again under `_key`), the visible declared columns (toggleable and `hiddenByDefault()` columns
included), the `groups()` column, and the `_recordUrl` / `_tooltips` / `_descriptions`
meta. Undeclared attributes, eager-loaded relations and `->hidden()` / `visible(false)`
columns stay on the server. So a row-action URL template (`{field}`), a row-action
`hiddenIf()` / `disabledIf()`, or a `needs: ['row']` handler sees only those fields — to
use another one, declare it as a column, or load the record by `$ctx->key()` in the
handler (`$ctx->row` comes from the client; re-read anything you authorize on). Selection,
reorder, inline edit and `$ctx->key()` identify rows by `_key`, so a uuid or custom
`$primaryKey` works, and a formatted `id` column (`formatUsing()`, a link, a money/date
format) no longer changes the key. Read `$ctx->key()`, not `$ctx->row['id']`: the latter
carries the formatted column value. A URL template takes the key as `{row._key}`.

#### `reorderable()` — drag-reorder

`->reorderable('sort_order')` adds drag handles and makes the column the default sort.
On drop the endpoint checks every id against the table's `query()` scope (422 otherwise),
then writes each id's index with one query update per row in a transaction. That is a
builder `update()`: Eloquent model events and observers do not fire, so a cache keyed on
them goes stale. When the host owns the write, pass it as the second argument:

```php
$s->table('pages')
    ->reorderable('sort_order', function (array $ids, Builder $query) {
        Pages::reorder($ids);           // your write: events, cache flush, audit log
        return Effects::make()->refreshTable('pages')->notify('Order saved');
    })
    ->query(fn () => Page::query());
```

The closure replaces the package's write (no transaction is opened for it), receives the
ids in their new order and a fresh scoped query, and may return `Effects`; anything else
falls back to `refreshTable`. Node: same call, `.reorderable("sort_order", (ids, query) => …)`.

#### Export — `ExportAction` + `Column::export()`

Put `ExportAction::make($s)` in a table's `headerActions()` (whole table) or
`bulkActions()` (the selection, with an "all matching rows" switch). It opens a dialog to
tick columns and pick a format, then downloads the rows with the table's current tab,
search, column search, filters and sort applied. The last pick is remembered per table.

```php
use Tbtop\Admin\Dsl\Actions\ExportAction;
use Tbtop\Admin\Dsl\ExportFormat;

$s->table('orders')
    ->columns([
        Column::make('number')->label('Order'),
        Column::make('total')->money('USD')
            ->export(as: fn ($cents) => $cents / 100),   // a number, not "12.50 USD"
        Column::make('note')->export(label: 'Internal note', enabled: false),
    ])
    ->headerActions([ExportAction::make($s)->authorize('export-orders')])
    ->bulkActions([ExportAction::make($s, [ExportFormat::Csv], filename: 'orders', name: 'exportSelected')])
    ->query(fn () => Order::query());
```

- **Values are what the table shows**, in CSV and XLSX alike: formatted dates, numbers and
  money, badge and select labels, booleans as Yes/No. `export(as:)` replaces the value,
  `fn(mixed $value, Model|object $row)`, `$value` being the raw column value.
- `export(label:)` renames the file header; `export(enabled: false)` leaves the column
  unticked in the dialog (the user can still tick it). A column without `export()` is
  ticked when visible.
- The file streams without queues. `maxRows` (default 50 000) caps it: a larger export
  is refused with a message to narrow it down. CSV is UTF-8 with a BOM; a text cell that
  starts with `= + - @` gets a leading `'`.
- Who may export is the action's `->authorize()`; the endpoint answers 404 to anyone else,
  and to an export action asked for another table's rows.
- An export is a custom action on the wire, so the MCP server lists it as excluded.

Node: `ExportAction.make(s, { formats: [ExportFormat.Csv], filename, maxRows, name })` and
`Column.make("note").export({ label, as, enabled })`.

#### Summaries — `Column::summarize()` + `Summary`

`->summarize(Summary ...$summaries)` adds a summary row under the table and closes each
row group with a subtotal row. A collapsed group keeps its subtotal under its header.

```php
use Tbtop\Admin\Dsl\Summary;

$s->table('orders')
    ->columns([
        Column::make('number'),
        Column::make('total')->money('UAH')->summarize(Summary::sum('Total'), Summary::avg()),
        Column::make('rating')->summarize(Summary::min(), Summary::max()),
        Column::make('status')->summarize(Summary::using(
            fn (Builder $query) => $query->where('status', 'paid')->count().' paid',
            label: 'Paid',
        )),
    ])
    ->query(fn () => Order::query());
```

- **Every matching row, not the page.** The built-ins (`sum`, `avg`, `min`, `max`, `count`)
  run as SQL aggregates over the table's query with its tab, search, column search and
  filters applied, sort dropped. In a group, over the whole group, including its rows on
  other pages. Each costs one query per table request (a group subtotal is one `GROUP BY`
  for the page's groups), so summarize columns, not every column. A column the viewer
  toggled off still runs its summaries: the server does not see client column toggles.
- **Formatted like the cells**: `money()`, `number()`, `date()` formats apply to
  sum/avg/min/max, as on screen. `count` is a plain integer; an average is rounded to
  two decimals unless `money()` or `number($decimals)` formats it. `formatUsing()` does not apply (it
  formats a row).
- **Labels**: the default is translated (`Sum`, `Average`, `Min`, `Max`, `Count`); pass a
  string to override it.
- **`Summary::using(fn, label:)`** gets a clone of the filtered query (narrowed to the group
  in a subtotal) and shows what it returns, number or text, unformatted.
- A built-in needs a column of the table's own query: `author.age` throws, use `using()`.
  `summarize()` on a `group()` column throws; put it on a child. Exports carry no summary row.
- Wire: the column carries `summaries: [{type, label?}]`; the rows response adds
  `summaries` (column → values in declared order) and `_groupSummary` on the first row of
  each group run.

Node: `Column.make("total").summarize(Summary.sum("Total"), Summary.using((query) => …, "Paid"))`;
the query driver needs the optional `aggregate()` for the built-ins.

#### `groups()` — row grouping

`->groups(string $column, bool $collapsible = false, bool $collapsed = false)` partitions
contiguous rows sharing `$column`'s value under a group header row. `collapsible: true`
turns each header into a toggle that hides or shows its group; `collapsed: true` starts
every group closed (and implies `collapsible`), so the table opens as a list of headers.
The open/closed state survives a refetch, poll or page change for the same group value,
and is remembered per table in the browser's localStorage (key
`tbtop:table.<name>.groups.<column>.v1`), so a reload keeps the groups each user opened or
closed. `collapsed: true` only sets the default for a group the user has never toggled.
It requires `->defaultSort($column, ...)` to already be set (throws
`InvalidArgumentException` otherwise) — grouping only makes sense on a sorted column,
since it partitions *contiguous* runs, not a full re-bucketing.

**Scope: single-page, client-side partitioning — not a cross-page aggregate.** The
client (`rowGroups.tsx`/`partitionRowGroups`) groups whatever rows are on the current
page after they arrive; a value split across two pages renders as two separate group
runs, one per page. This is intentionally not a server-side `GROUP BY` or a
cross-page rollup. Grouping is also v1-incompatible with drag-reorder: `grid.tsx` skips
grouping entirely while reorder is active (`groupsActive = Boolean(groups) &&
!reorderActive`), since the group partition would fight the optimistic drag order.

```php
$s->table('posts')
    ->defaultSort('published', 'desc')
    ->groups('published') // requires defaultSort('published', ...) above

// Collapsible groups, every one closed at first
$s->table('orders')
    ->defaultSort('status')
    ->groups('status', collapsed: true)
```

#### `poll()` — auto-refresh rows

`->poll(int $seconds)` re-fetches the current page of rows every `$seconds` (minimum 5;
below it throws) through the same table endpoint, with the user's search, filters, sort,
tab and page. It is for lists that change under the user — an order queue, an import log.
The refresh is silent: the old rows stay on screen with no loading overlay. One failed
tick keeps them and tries again; a second failure in a row shows the table's error state
with a retry button, so stale rows never pass for current ones. A tick that lands while a
slow fetch is still running is skipped rather than cancelling it. Polling pauses while the browser tab is
hidden (one refetch on return) and while any row is selected, because new rows clear the
selection a bulk action is about to use. An inline cell with an unsaved edit keeps the
edit. For a change the page itself makes, the `refreshTable` effect is still the right
tool; `poll()` covers changes made elsewhere.

```php
$s->table('orders')
    ->columns([...])
    ->query(fn () => Order::query()->latest())
    ->poll(10)
```

#### `softDeletes()` — soft-delete convenience layer

For a model using the `SoftDeletes` trait, `->softDeletes($s, Model::class)` composes
existing primitives in one call:

- **Tabs (prepended):** `active` (default — the global SoftDeletes scope hides trashed
  rows), `trashed` (`onlyTrashed()`), `withTrashed` (`withTrashed()`). Labels: Active /
  Trashed / All. `active` lands first so it is the default tab.
- **Row actions (appended):** `RestoreAction` (gray) + `ForceDeleteAction` (danger, confirmed).
- **Bulk actions (appended):** `restoreSelected` + `forceDeleteSelected`.

Everything **merges** with config already set — call `->softDeletes()` **after** your own
`tabs()`/`rowActions()`/`bulkActions()`, never before. Opt parts out with
`['rowActions' => false, 'bulkActions' => false, 'tabs' => false]`.

The restore/force handlers read the table's own `query()` without the SoftDeletes scope and
with `deleted_at` set (the effect of `onlyTrashed()`), narrowed to the request's keys: the table's scope holds (a table of the user's own posts restores
only those), and force delete never reaches a live row. A key outside that is a 404 on a
row action and skipped in a selection. The tab query closures ride the existing
`TableQuery::applyTab` seam (no table-query change).
The first parameter is the `S` builder: the helpers register their actions in the
request-scoped action registry the HTTP layer dispatches by name.

```php
// from apps/demo/app/Admin/Pages/SoftDeletesDemoPage.php
$s->table('posts')
    ->columns([Column::make('title')->label('Title')->translatable()])
    ->query(fn () => Post::query())
    ->rowActions([
        $s->action('delete')->label('Delete')->color('danger')
            ->confirm('Delete post?', 'It moves to the Trashed tab.')
            ->handle(fn ($ctx) => Effects::make()->refreshTable('posts'), needs: ['row']),
    ])
    ->softDeletes($s, Post::class) // tabs + restore/forceDelete, merged after delete
    ->toNode(),
```

`RestoreAction` / `ForceDeleteAction` (in `Tbtop\Admin\Dsl\Actions`) are also usable
standalone: `RestoreAction::make($s, Model::class)`, `::bulk(...)`,
`ForceDeleteAction::make(...)`, `::bulk(...)`. Each returns an `ActionBuilder`, so
label/icon/color stay chainable. Put them among a table's `rowActions()` (`make`) or
`bulkActions()` (`bulk`) whose `query()` is over that model: an action no such table
holds answers 404.

On a record's own page (no table), use `RestoreAction::forRecord($s, $record)` /
`ForceDeleteAction::forRecord($s, $record)` with the record the page loaded under its own
checks: the action acts on that record, never on an id from the request, and only while it
is in the trash (404 otherwise). An optional `Effects $tail` replaces the default notify,
e.g. a redirect back to the list after a force delete:

```php
$post = Post::withTrashed()->findOrFail(request()->route('post'));
// ...
$s->actionsRow([
    RestoreAction::forRecord($s, $post),
    ForceDeleteAction::forRecord($s, $post, tail: Effects::make()->redirect(PostsPage::url())),
]),
```

### Column

Instantiate with `Column::make(string $name)`.

**Full method list: [api/tables.md](./api/tables.md#column)** — generated from source.
The groups below explain what the reference cannot.

**Kind methods are exclusive.** `badge()`, `boolean()`, `toggle()`, `money()`, `date()`,
`link()`, `image()`, `textInput()`, … each set the column's single `kind`; chaining two
keeps only the last one and silently drops the earlier one's config.

**Display kinds.** `kind()` picks how a cell renders; the sugar methods set it and store
format metadata in one call: `date()`, `datetime()`, `time()`, `number()`, `money()`,
`boolean()`, `badge()`, `iconMap()`, `image()`, `color()`, `link()`. Formatting itself
happens server-side in `Tbtop\Admin\Http\KindFormat`, shared with `displayValue` so a
value looks identical in a table cell and a detail view.

> **`money()` takes minor units.** The stored value is divided by 100 — pass cents, not
> a decimal amount.

> **`formatUsing()` replaces kind formatting, it does not layer on top.** When both are
> set, `ColumnProjection` returns the closure's output and the kind's formatter never
> runs — so a `formatUsing` on a `money()` column must do its own currency rendering.

**Visibility.** Three different things: `hidden()` drops the column from the wire
entirely; `visible(fn)` decides that per request, server-side; `toggleable()` ships the
column and lets the user hide it, with the second argument choosing the initial state.
A `hidden()` column, or one `visible(fn)` turns off for this request, is also dropped from
search, per-column search and sort, so `?search=` and `?sort=` cannot probe it. To search
a field without showing it, name it in the table-level `->searchable(['email', ...])`
instead: that list is by field name and needs no column.

**Order and width.** The user arranges columns in the same Columns menu (drag an entry by
its grip, or Alt+↑/↓) and resizes one by dragging its header's right edge (double-click
restores the declared `width()`). Both are client-only and saved per table in
`localStorage` (`tbtop:table.<name>.layout.v1`), next to the visibility choice; a column
added later goes to the end of a saved order, the leading `sticky()` columns never move, and the menu's reset entry clears both. The
declared column order stays the default. Without the Columns menu (`columnToggle(false)`,
embedded tables) the declared order holds. `columnToggle(false)` tables still resize
(double-click resets a width); embedded ones don't.

**Inline editing.** `toggle()`, `textInput()`, `numberInput()` and `selectColumn()` make
a cell editable in place; each requires `onSave(fn)` or `columns()` throws. Add `rules()`
for per-cell validation, `options()` for the select variant and `step()` for the number
variant (`step('0.01')` for decimals). The save posts to the cell endpoint and returns
effects — see [wiring.md](./wiring.md) and
[Recipe 7](./recipes.md#recipe-7--inline-editable-column-toggle--onsave).

> **Editable cells ship the stored value raw.** `formatUsing()` and the kind formatters
> (`number(2)`, `date()`, …) are skipped for an editable column — the editor has to
> round-trip what is in the database, and `"1,234.56"` is not a number. Use
> `prefix()`/`suffix()` for the unit instead of formatting it into the value.

**Affixes.** `prefix()` / `suffix()` take a string or a display node and render it next
to the cell value in display mode for any kind (boolean ignores them), and inside the
inline editor for text / number / select columns. Typical use:
`Column::make('price')->numberInput()->step('0.01')->suffix('USD')`.

**Badges.** `badge()` maps a stored value to its text and color, keyed by the raw value. It
takes one of two forms, on `Column` and on `displayValue(...)` alike:

- an inline map — `['in_progress' => ['label' => __('In progress'), 'color' => Color::Warning]]`.
  Both keys are optional, so `['color' => ...]` or `['label' => ...]` alone works;
- an enum class — `badge(OrderStatus::class)` reads `HasLabel`/`HasColor` from
  `Tbtop\Admin\Contracts\` (Filament-compatible signatures), keys by `->value` (`->name` for a
  pure enum) and falls back to the case name for the label. `displayValue($order->status)`
  accepts the enum instance directly.

The color-only map `['paid' => Color::Success]` was removed in 0.10 and throws; write
`['paid' => ['color' => Color::Success]]`.

A value missing from the map shows as stored, in gray. An unknown descriptor key (`'colour'`),
an empty label or a non-string color throws `InvalidArgumentException`. Keys must match what
the row serializes to: a boolean cast arrives as `true`/`false`, so map a computed value
instead:

```php
// from apps/demo/app/Admin/Pages/PostsIndexPage.php
Column::make('status')
    ->label('Status')
    ->formatUsing(fn ($value, Post $post) => $post->published ? 'published' : 'draft')
    ->badge([
        'published' => ['label' => 'Live', 'color' => Color::Success],
        'draft' => ['label' => 'Draft'],
    ])
    ->toggleable(),

Column::make('published_at')
    ->label('Published')
    ->date('Y-m-d')
    ->sortable()
    ->toggleable(true, true), // toggleable, hidden by default

Column::make('published_time')
    ->time('H:i')
    ->label('Published time')
    ->noWrap(),
```

#### Line breaks — `wrap()`, `truncate()`, `noWrap()`, `lineClamp()`

A cell wraps by default. Four modes change that; they are mutually exclusive and the last call
wins:

| Method | Cell |
|---|---|
| `wrap()` | wraps onto as many lines as it needs (the default) |
| `truncate()` | one line, cut with an ellipsis |
| `noWrap()` | one line, never cut — the column widens instead |
| `lineClamp(2)` | wraps onto at most 2 lines, ellipsis on the last |

```php
Column::make('intro')->label('Intro')->translatable()->lineClamp(2)->width('320px'),
```

- `lineClamp()` cuts the value only: `description()` still shows under it in full. On a group
  column it applies to each child that picks no line-break mode of its own.
- The clamped text is not repeated on hover — add `tooltip(fn ($row) => …)` if the full text
  matters. `lineClamp(0)` throws `InvalidArgumentException`.
- Without `width()` the table may give the column room enough that it never reaches the limit.

#### `visibleFrom()` — columns that start hidden on a narrow table

```php
Column::make('views')->label('Views')->number()->visibleFrom('md'),
```

- The column is hidden by default while the **table** is narrower than the breakpoint:
  `sm` 24rem, `md` 28rem, `lg` 32rem, `xl` 36rem (Tailwind's `@container` sizes). It is the
  table's own width, not the window's, so a table beside the sidebar, in a modal or in a
  relation manager behaves the same at the same width.
- It is only the default. The column menu shows it unticked while it is hidden; ticking it is
  an explicit choice, stored like any other, and wins at every width. Unticking it on a wide
  table hides it everywhere too.
- It works without `toggleable()`; combined with `toggleable(true, true)` the column stays
  hidden at every width until the user turns it on. Exports ignore it.
- Any value but `sm|md|lg|xl` throws `InvalidArgumentException`.

#### `sticky()` — columns pinned on horizontal scroll

A wide table scrolls sideways inside its frame. `sticky()` pins a column to the left edge so
the row stays identifiable while the rest slides under it:

```php
$s->table('orders')->columns([
    Column::make('number')->label('Order')->sticky(),
    Column::make('customer.name')->label('Customer')->sticky(),
    Column::make('total')->money('EUR'),
    // … more columns than the screen fits
]);
```

- Sticky columns must **lead** `columns()`: a sticky column after a scrolling one throws
  `InvalidArgumentException` (it would slide over its neighbour). Several stack left to right.
- On a group column, call `sticky()` on the group, not on its children — a sticky child throws.
- The row-selection checkbox (bulk actions) and the drag-reorder handle pin with them; row
  actions scroll. A user hiding a sticky column via the column toggle just shortens the run.
- Offsets are measured from the rendered header, so no `width()` is needed. A long sticky
  column eats the scroll area — keep it short with `width()` or `truncate()`.

#### `individuallySearchable()` — per-column search

Each `individuallySearchable()` column gets its own search box in the table header
(`ColumnSearchInput`), separate from the table's global search. Every instance debounces
independently (300ms) — typing in one column's box never resets another's timer. Values
persist in the URL under `t[{table}][colSearch][{column}]`, alongside `filters`/`search`.

### ActionBuilder

Instantiate via `$s->action(string $name)`. Every action needs exactly one spec method
(`url`, `submit`, `handle`, `modal`, or `custom`) — calling two throws.

**Names are unique per page.** Endpoints resolve forms, actions, tables, charts and stats by
name alone (the client posts `/actions/{name}`), so two included entries of one kind under
one name throw a `LogicException` when the page is built. Two tables that each carry
`DeleteAction::make($s, …)` both get the default name `delete`: pass `name:` to one of
them. An action no endpoint answers (no `handle()`, no `query()`: a `url()`, a `submit()`, a
`custom()` client handler such as `ExportAction`) may repeat, and a `when(false)` entry
neither clashes nor hides an included one.

> **Full method list: [api/actions.md](./api/actions.md)** — generated from source. The
> table below covers the spec methods and the ones with real gotchas; styling helpers
> (`size`, `outlined`, `link`, `button`, `badge`) are in the reference.

| Method | Signature | Purpose |
|---|---|---|
| `label` | `label(string $label): self` | Button label |
| `color` | `color(string $color): self` | Button color, e.g. `'primary'`, `'danger'` |
| `keybinding` | `keybinding(string $keys): self` | Keyboard shortcut, e.g. `'mod+s'` |
| `url` | `url(string $href): self` | **Spec.** Client-side navigation to a static URL (`{row.*}` templates resolve per row). Unlike `url()` on nav items, commands and stats it is not a setter: a second spec throws. Not `link()`, which only styles the trigger |
| `openUrlInNewTab` | `openUrlInNewTab(bool $condition = true): self` | Opens the `url()` target in a new browser tab; call order does not matter, no effect without `url()` |
| `submit` | `submit(?string $form = null): self` | **Spec.** Submit a form; optional form name (defaults to the enclosing form) |
| `handle` | `handle(Closure $handler, array $needs = []): self` | **Spec.** Server action handler; `$needs` declares payload sources (`'form'`\|`'row'`\|`'selection'`) |
| `modal` | `modal(string $title, Node\|FormBuilder\|JsonSerializable\|null $body = null, ?string $description = null): self` | **Spec.** Opens a modal dialog |
| `modalWidth` | `modalWidth(string $width): self` | Modal dialog width: `'sm'`\|`'md'`\|`'lg'`\|`'xl'`\|`'2xl'`\|`'3xl'`\|`'4xl'`\|`'5xl'`\|`'6xl'`\|`'7xl'`\|`'full'`; only valid after `modal()`, defaults to `'md'` |
| `slideOver` | `slideOver(bool $slideOver = true): self` | Renders the modal as a right-anchored, full-height slide-over panel instead of a centered dialog; only valid after `modal()` |
| `query` | `query(callable $fn, array $needs = ['row']): static` | Backend data source for a modal; emits `query: true` + `queryNeeds`. The closure runs on open and feeds the modal body (a form prefills from it). Only valid after `modal()` |
| `confirm` | `confirm(string $title, ?string $description = null): self` | Adds a confirmation dialog before the action fires |
| `authorize` | `authorize(string $ability, mixed $arg = null): self` | Server-side `Gate::allows($ability, $arg)` check; a failing check drops the action from the wire entirely. See "Authorization" below for the collection points that enforce it |
| `custom` | `custom(string $handler, array $params = []): self` | **Spec.** Delegates to a named client-side handler |

#### Modal body and its actions

A modal has no footer slot: `modal()` takes one body node and renders it in a scrollable
area. Put the Save/Cancel buttons in an `actionsRow` as the **last child of the body** —
they scroll with the content (on short viewports the user scrolls down to reach them).
The prebuilt `EditAction`/`CreateAction` append that row for you; a hand-rolled
`->modal($form)` must include its own.

#### Authorization — `authorize()`

`->authorize($ability, $arg = null)` runs a `Gate::allows($ability, $arg)` check and, on
failure, drops the action from the wire entirely — it mirrors Filament's `Gate::allows()`
auto-hide rather than disabling the button. Check `isAuthorized(): bool` to inspect the
result directly.

**Filtering happens in the `Node` constructor**, so every node gets it however it was built —
an `S` layout factory, a builder's `toNode()`, or a hand-written `new Node('customBlock',
['children' => [...]])`. Put actions in a node's `children` or `fields` and unauthorized ones
never reach the wire. `TableBuilder` covers its own keys (`columns`, `filters`, `rowActions`,
`headerActions`, `bulkActions`) the same way.

You do not need to filter anything yourself. If you assemble actions outside any node — a
plain array you serialize by hand — check `isAuthorized()` per action.

This is defense in depth, not the only line: `ActionController` and `ActionDataController`
re-check `isAuthorized()` at dispatch time and throw a 404 (not a 403) for an unauthorized
direct POST/fetch to an action's endpoint — the same "pretend it doesn't exist" posture as a
missing handler, closing the gap a client that ignores the hidden button could otherwise open.

### Prebuilt action presets (`Tbtop\Admin\Dsl\Actions`) — and why to reach for them

Thin factories over `$s->action()` + `Effects` for the common record operations. They save
you the danger-color + confirm + needs-wiring boilerplate and return a **chainable**
`ActionBuilder`, so you keep the full fluent API. Reach for these before hand-rolling a
delete/edit/clone — they bake in the right defaults and stay overridable.

Import them from that namespace, e.g. `use Tbtop\Admin\Dsl\Actions\{CreateAction, EditAction, DeleteAction};`.

**The registry mandate (read this first).** Every preset takes `S $s` as its first argument
for one non-negotiable reason: it builds the action via `$s->action()`, which both *creates*
and *registers* the builder in the request-scoped action registry that the HTTP layer
dispatches by name. **A bare `ActionBuilder` (one constructed without going through `$s`)
404s at dispatch** — the server cannot find its handler. So never `new ActionBuilder(...)`
for a server action; always go through `$s->action()` or a preset that does.

| Preset | Signature | Shape |
|---|---|---|
| `EditAction` | `make(S $s, FormBuilder $form, Closure $loadUsing, Closure $saveUsing, string $name = 'edit', ?string $title = null, ?string $saveName = null): ActionBuilder` — `null` title falls back to the translated `tbtop-admin::admin.edit.title` | Modal + `query` (preload). `$form` holds fields only — the helper appends an inner Save+Cancel `actionsRow`. `$loadUsing` keys must match field names; `$saveUsing` runs the update (void → notify+closeModal+refreshTable) |
| `CreateAction` | `make(S $s, FormBuilder $form, Closure $storeUsing, array $defaultRecord = [], string $name = 'create', ?string $title = null): ActionBuilder` — `null` title falls back to the translated `tbtop-admin::admin.create.title` | Modal, no `query` — the form's own defaults reach the client via the normal `collectedForms()` path. `$form` holds fields only; the helper appends an inner Store+Cancel `actionsRow`. `$storeUsing` runs the insert (void → notify+closeModal+refreshTable) |
| `ViewAction` | `make(S $s, Closure $loadUsing, Closure $render, string $name = 'view', string $title = 'View record'): ActionBuilder` | Modal + `query` (preload); close-only, no save. `$render` builds the body **once at author time** — bind live per-row values with `S::displayValue(null)->field($name)` nodes resolved client-side from `$loadUsing`'s result |
| `DeleteAction` | `make(S $s, Closure $using, string $name = 'delete', bool $bulk = false): ActionBuilder` | Danger + confirm server action; `$using` deletes. `bulk: true` switches to `needs: ['selection']` (empty selection → benign notify) |
| `ReplicateAction` | `make(S $s, Closure $using, string $name = 'replicate'): ActionBuilder` | Server action; `$using` clones. No auto-redirect — return a `redirect` effect from `$using` for edit-after-clone |
| `RestoreAction` / `ForceDeleteAction` | `make(S $s, string $model): ActionBuilder`, `::bulk(...)` | Soft-delete row/bulk actions; usually applied for you by `->softDeletes()` |
| `FormActions` | `save(S $s, string $label = 'Save'): ActionBuilder` · `saveCancel(S $s, string $cancelUrl, string $saveLabel = 'Save', array $extra = []): Node` | Form-footer button presets — a single submit, or a Save+Cancel row |
| `ExportAction` | `make(S $s, array $formats = [ExportFormat::Csv, ExportFormat::Xlsx], ?string $filename = null, int $maxRows = 50_000, string $name = 'export'): ActionBuilder` | Table header or bulk action: column-picker modal, then a streamed CSV/XLSX download of the table's rows as filtered and sorted. See [Export](#export--exportaction--columnexport) |

`DeleteAction` in a row and a bulk action, straight from the demo:

```php
// apps/demo/app/Admin/Pages/PostsIndexPage.php
DeleteAction::make($s, name: 'delete', using: function (ActionCtx $ctx): void {
    Post::whereKey($ctx->key())->delete();
}),
// bulk — empty selection is a benign notify; the closure overrides the tail:
DeleteAction::make($s, name: 'delete-selected', bulk: true, using: function (ActionCtx $ctx): Effects {
    $count = Post::whereKey($ctx->selection)->delete();

    return Effects::make()->notify("Deleted {$count} post(s)")->refreshTable('posts');
}),
```

`ReplicateAction` returns a `redirect` from its own closure to edit the clone:

```php
// apps/demo/app/Admin/Pages/PostsIndexPage.php
ReplicateAction::make($s, using: function (ActionCtx $ctx): Effects {
    $clone = Post::query()->whereKey($ctx->key())->firstOrFail()->replicate();
    $clone->slug = $clone->slug.'-copy-'.uniqid();
    $clone->save();

    return Effects::make()->notify('Post replicated')->redirect("/admin/posts/{$clone->id}/edit");
}),
```

`CreateAction` in a table's `headerActions`, rendered as a slide-over panel via
`->slideOver()`:

```php
// apps/demo/app/Admin/Pages/PostsIndexPage.php
CreateAction::make(
    $s,
    form: $s->form('quickCreatePost', [
        $s->text('title')->label('Title')->required()->rules('max:200')->translatable(),
        $s->slug('slug')->label('Slug')->required()
            ->fromField('title')
            ->rules(['max:200', 'regex:/^[a-z0-9-]+$/', 'unique:posts,slug']),
    ]),
    storeUsing: function (ActionCtx $ctx): Effects {
        Post::create($ctx->form);

        return Effects::make()->notify('Post created')->closeModal()->refreshTable('posts');
    },
    defaultRecord: ['title' => null, 'slug' => ''],
    name: 'quickCreate',
    title: 'Quick create',
)->label('Quick create')->slideOver(),
```

`ViewAction` widened past the default `'md'` with `->modalWidth('2xl')`, its body built from
`field()`-bound `displayValue` blocks that resolve against `loadUsing`'s result per row:

```php
// apps/demo/app/Admin/Pages/PostsIndexPage.php
ViewAction::make(
    $s,
    name: 'viewPost',
    title: 'Post detail',
    loadUsing: fn (ActionCtx $ctx): array => Post::query()
        ->whereKey($ctx->key())->firstOrFail()
        ->only(['slug', 'published', 'views']),
    render: fn () => $s->stack([
        $s->displayText('Slug')->variant('subheading'),
        $s->displayValue(null)->field('slug'),
        $s->displayText('Published')->variant('subheading'),
        $s->displayValue(null)->boolean()->field('published'),
        $s->displayText('Views')->variant('subheading'),
        $s->displayValue(null)->field('views'),
    ]),
)->modalWidth('2xl'),
```

#### `FormActions` — form-footer button presets

`FormActions` removes the boilerplate `actionsRow([... submit() ..., ... url() ...])` at
the bottom of a form. Two entry points:

- **`FormActions::save($s, $label = 'Save'): ActionBuilder`** — a single primary submit
  button (with the `mod+s` keybinding). Returns a chainable `ActionBuilder`, so wrap it in
  your own `actionsRow` or chain more on it.
- **`FormActions::saveCancel($s, $cancelUrl, $saveLabel = 'Save', $extra = []): Node`** — a
  complete footer `Node`: a primary Save submit plus a Cancel button that navigates
  to `$cancelUrl` via `url()`. `$extra` is a list of additional `ActionBuilder`s appended to the row. Drop
  the returned `Node` straight into the form's children.

```php
// equivalent to the create form's footer, using the preset
$s->form('post', [
    ...$this->postFormSections($s, 'unique:posts,slug'),
    FormActions::saveCancel($s, '/admin/posts', saveLabel: 'Create'),
])
```

What this replaces is a hand-rolled `actionsRow` holding a `save` submit and a `cancel`
`url()` action; the demo pages have all migrated to the helper. Because `FormActions::save` routes
through `$s`, the submit action is registered like any other — the registry mandate above
holds.

`RecordAction` (same namespace) is the shared internal the server presets build on:
`server()` / `bulk()` wire the server-action-with-default-tail, and a void/null closure
falls back to that tail. You rarely call it directly.

#### Worked example — `EditAction` modal with load/save

```php
// apps/demo/app/Admin/Pages/PostsIndexPage.php
EditAction::make(
    $s,
    name: 'editPublication',
    title: 'Edit publication',
    saveName: 'savePublication',
    form: $s->form('postPublication', [
        $s->boolean('published')->label('Published')->rules('boolean'),
        $s->date('published_at')->label('Published at')
            ->rules('nullable|date')->hiddenIf('published', '=', false),
    ]),
    loadUsing: fn (ActionCtx $ctx): array => Post::query()
        ->whereKey($ctx->key())->firstOrFail()
        ->only(['published', 'published_at']),
    saveUsing: function (ActionCtx $ctx): Effects {
        Post::whereKey($ctx->key())->update([
            'published' => (bool) ($ctx->form['published'] ?? false),
            'published_at' => $ctx->form['published_at'] ?? null,
        ]);

        return Effects::make()->notify('Publication updated')->closeModal()->refreshTable('posts');
    },
)->label('Publication')->hiddenIf('published', '=', false)
```

See the full round-trip walkthrough in
[recipes.md](./recipes.md) (Recipe 6).

### Tab

Instantiate with `Tab::make(string $name)`. Passed to `TableBuilder::tabs()`.

**Full method list: [api/tables.md](./api/tables.md#tab)** — generated from source.

| Method | Signature | Purpose |
|---|---|---|
| `label` | `label(?string $label): self` | Tab label (defaults to the raw name) |
| `query` | `query(Closure $query): self` | Query scope applied when this tab is active |
| `count` | `count(bool $count = true): self` | Row-count badge on the tab — **off by default because it costs one extra count query per tab** |
| `description` | `description(string $description): self` | Subtitle shown under the **page title** while this tab is active — not text on the tab itself |
| `icon` | `icon(string $name, string $position = 'left'): static` | Kebab-case Lucide icon on the tab |
| `tooltip` | `tooltip(string $text): static` | Hover tooltip |

> **Not the same as `$s->tabs()`.** These are table *filter scopes*; `$s->tabs()` is a layout
> container splitting page content into panels. Unrelated concepts, similar names.

```php
// from apps/demo/app/Admin/Pages/PostsIndexPage.php
Tab::make('published')->label('Published')
    ->query(fn ($q) => $q->where('published', true)),

Tab::make('draft')->label('Draft')
    ->query(fn ($q) => $q->where('published', false))
    ->count(),
```

### Stat

Instantiate with `Stat::make(string $label)` (or via `$s->stat(string $label)`).

**Full method list: [api/blocks.md](./api/blocks.md#stat)** — generated from source.

`value()` takes a scalar or a `Closure` resolved at render time. `delta()` adds a trend
indicator and `sparkline()` a mini chart. `poll(int $seconds)` re-invokes the value closure
on an interval via the page data endpoint — **the 5-second floor throws in PHP and is
clamped again client-side**. `params()` renders filter fields in the card (same field
builders as chart params); each change refetches the stat, and the value closure receives
their current values as `array $params` — their defaults at first render. Param values come
from the query string: a select with static `options()` accepts only those values, other
fields take `rules()` (`->rules('integer|min:1')`), and a failing value answers 422 before the
closure runs. `url($href)` makes
the whole card a link (a dashboard KPI that opens its list); `openUrlInNewTab()` opens it in
a new browser tab. **`url()` and `params()` don't combine** — `toNode()` throws, a control
can't sit inside a link. **`poll()` and `params()` need `$s->stat()`**: it registers the stat
for the data endpoint, a bare `Stat::make()` answers 404 there. Call `->toNode()` to embed a
`Stat` in a layout node.

```php
// from apps/demo/app/Admin/Pages/DashboardPage.php
Stat::make('Total Posts')
    ->value(fn () => DB::table('posts')->count())
    ->description('All time')
    ->icon('file-text')
    ->color(Color::Primary)
    ->toNode()

// A KPI with a period switch: the closure re-runs on every change.
$s->stat('Signups')
    ->params([$s->select('period')->options([
        ['value' => '7', 'label' => '7 days'], ['value' => '30', 'label' => '30 days'],
    ])->default('7')])
    ->value(fn (array $params) => User::where('created_at', '>=', now()->subDays((int) $params['period']))->count())
    ->toNode()
```

Only `value` is re-resolved; `description`, `delta` and `sparkline` stay as declared.

### ChartBuilder

Returned by `$s->chart(string $name, string $type, array $opts = [])`. The `$type`
drives the recharts component on the client: `'line'`, `'bar'`, `'area'`, `'pie'` or `'donut'`.

**Full method list: [api/blocks.md](./api/blocks.md#chartbuilder)** — generated from source.

`query()` makes the chart dynamic (fetched via the page data endpoint); `params()` renders
filter fields above it whose values reach the query closure; `poll()` re-fetches on an
interval. Static data goes in `$opts['data']` with no `query()` call. Call `->toNode()`
when the builder is used inside a layout.

```php
$s->chart('postsOverTime', 'line', [
    'title' => 'Posts over time',
    'xKey' => 'period',                                     // x-axis column of each row
    'series' => [['dataKey' => 'count', 'label' => 'Posts']], // one line per series
])
    ->params([$s->select('interval')->options([
        ['value' => 'day', 'label' => 'Day'], ['value' => 'month', 'label' => 'Month'],
    ])->default('month')])
    ->query(fn (Request $request, array $params) => Post::query()
        ->selectRaw("strftime(?, created_at) as period, count(*) as count",
            [$params['interval'] === 'day' ? '%Y-%m-%d' : '%Y-%m'])
        ->groupBy('period')->orderBy('period')->get())
    ->poll(30)
    ->toNode();
```

Rows are flat: every series `dataKey` plus the `xKey` (line/bar/area) or `nameKey`
(pie/donut) column. `strftime` is SQLite — swap for your driver's date formatter.

---

## Effects — closed set

A server action or `onSubmit` handler must return an `Effects` instance. Effects are
chained; all declared effects execute in order on the client.

```php
return Effects::make()
    ->notify('Saved')
    ->refreshTable('posts');
```

The full set is **closed** — do not add new effect kinds to this package. If you
need client behavior outside this list, use `->custom()` on an `ActionBuilder` with
a named client-side handler, or let the server do a full Inertia redirect.

| Method | Signature | What the client does |
|---|---|---|
| `notify` | `notify(string $message, string $kind = 'success'): self` | Shows a toast notification; `$kind` controls the style (e.g. `'success'`, `'error'`) |
| `redirect` | `redirect(string $href): self` | Navigates to the given URL (Inertia visit) |
| `refreshTable` | `refreshTable(?string $table = null): self` | Re-fetches the named table. With `null` it falls through: the enclosing table → **every** mounted table → a full page reload when none is registered |
| `resetForm` | `resetForm(?string $form = null): self` | Resets the **nearest enclosing** form to its `record` state. ⚠️ The `$form` name is currently ignored client-side — passing one does not target that form |
| `closeModal` | `closeModal(): self` | Closes the modal the action ran in. From a form `onSubmit` handler (delivered as Inertia flash) it closes the **topmost open** modal; a no-op when none is open |
| `haltModal` | `haltModal(string $message, string $kind = 'error'): self` | Surfaces `$message` **inside the still-open modal** (e.g. a server-side validation failure) — does not close it, unlike every other effect that touches a modal |
| `copyToClipboard` | `copyToClipboard(string $text): self` | Writes `$text` to the clipboard and toasts on success; a failed write stays silent |
| `setFormData` | `setFormData(array $data): self` | Replaces each key's value in the **nearest enclosing form**, which stays mounted and **dirty** — no reload, no DB write. Requires the action to have received the form (`->needs('form')`) |

### `setFormData` — server-computed values into the open form

`setFormData` is for an action that recomputes part of a form the user is still
editing (a price the server owns, a repeater the server expands). The keys are
**top-level field names** and each value **replaces** the field wholesale:

```php
return Effects::make()
    ->notify('Recalculated')
    ->setFormData(['total' => 4200, 'lines' => $recomputedLines]);
```

Rules that bite:

- **Top-level names only.** A dotted path (`'lines.0.price'`) is **not** a path into
  the value — it is ignored with a console warning. Send the whole `lines` value.
- **Order `setFormData` last.** `resetForm` after it overwrites the write; the effects
  run in the order you push them.
- **Do not combine it with `refreshTable` or `redirect`.** `refreshTable` without a
  table controller falls back to a full `router.reload()`, and the refreshed props make
  the form re-sync to its initial state — either one discards what `setFormData` just
  wrote.

---

## Effects vs server redirect vs string href — which to return

A submit/action handler can move the user three different ways. Pick by **where the
navigation decision is made**:

| You want… | Return | When |
|---|---|---|
| Stay on the page, show a toast / refresh a table | `Effects::make()->notify(...)` (no redirect) | The common case — save in place |
| Navigate after a server decision | `Effects::make()->redirect($url)` | You computed the URL from data only the server has (the new record's id) |
| Navigate to a fixed, known URL on a **button** (no server work) | `->url($url)` on the action (a spec, not a handler) | A Cancel/Back button — pure client navigation, no round-trip |
| Redirect straight out of `onSubmit` | **return a string** (the URL) | A create form that lands on the new edit page |

The two redirect forms are not interchangeable:

**`onSubmit` returning a string** — an Inertia redirect, used by the create form to jump to
the freshly-created record:

```php
// apps/demo/app/Admin/Pages/PostCreatePage.php
->onSubmit(function (ActionCtx $ctx): string {
    $post = Post::create($ctx->form);

    return "/admin/posts/{$post->id}/edit";   // string return = redirect
})
```

`MediaNewPage` returns a string the same way (`return '/admin/media';`,
`apps/demo/app/Admin/Pages/MediaNewPage.php`).

**A handler returning a `redirect` effect** — used by the edit page's delete action, which
notifies *and* navigates:

```php
// apps/demo/app/Admin/Pages/PostEditPage.php
->handle(function (ActionCtx $ctx): Effects {
    Post::whereKey($ctx->request->route('post'))->delete();

    return Effects::make()->notify('Post deleted')->redirect('/admin/posts');
})
```

Rule of thumb: a **string return** is a bare redirect (no toast). An **`Effects` redirect**
lets you chain a `notify` (or `refreshTable`) alongside the navigation. A **`url()` spec**
is for buttons that never touch the server. Do not invent a new effect to navigate — the
three forms above cover every case (the effect set is closed).

---

## Conditional visibility — `Cond` builder vs string shorthand

Fields and columns can show/hide/enable/disable based on other field values, evaluated
**client-side** in real time. There are two ways to express the condition, and they produce
the same wire shape:

**String shorthand** — `->hiddenIf('field', 'op', value)` / `->disabledIf('field', 'op', value)`.
Use for a single comparison. The operators are `=` `!=` `>` `>=` `<` `<=`:

```php
// apps/demo/app/Admin/Pages/Concerns/PostFormFields.php
$s->date('published_at')->label('Published at')->rules('nullable|date')
    ->hiddenIf('published', '=', false),   // hide the date until "published" is on
```

```php
// apps/demo/app/Admin/Pages/Concerns/PostFormFields.php (inside a repeater)
$s->text('url')->label('URL')
    ->hiddenIf('type', '!=', 'link'),      // only show URL when type === 'link'
```

The same shorthand drives a row action's visibility — the demo hides the publication modal
on rows that are already drafts:

```php
// apps/demo/app/Admin/Pages/PostsIndexPage.php
->label('Publication')->hiddenIf('published', '=', false)
```

**`Cond` builder** — `Cond::all(...)` / `Cond::any(...)` / `Cond::not(...)` wrapping leaf
conditions (`Cond::truthy('f')`, `Cond::eq('f', v)`, `Cond::neq`, `Cond::in`, `Cond::gt`, …).
Use when you need a combinator (AND / OR / NOT) or a leaf the shorthand has no symbol for
(`truthy`, `empty`, `notEmpty`, `in`, `notIn`):

```php
// apps/demo/app/Admin/Pages/Concerns/PostFormFields.php
Rating::make('rating')->label('Rating')->max(5)
    ->set('min', 0)->set('step', 0.1)
    ->rules('nullable|numeric|min:0|max:5')
    ->disabledIf(Cond::not(Cond::truthy('published'))),  // enabled only when published
```

`->disabledIf('published', '=', false)` would be *almost* the same, but `Cond::truthy`
treats `0`/`''`/`null` uniformly as falsy — the shorthand `=` compares to one literal. Reach
for `Cond` when "is this field set/on at all" matters more than one exact value, or when the
condition is a boolean combination of several fields.

`hiddenIf`/`disabledIf` both accept **either** a `Cond` instance **or** the
`(field, op, value)` string triple as their first argument — the signature is
`hiddenIf(Cond|string $condOrField, string $op = '', mixed $value = null)`.

---

## Action handler context

Every server action handler and `onSubmit` closure receives an `ActionCtx`:

```php
->handle(function (ActionCtx $ctx): Effects {
    // $ctx properties available based on `needs`:
    // $ctx->request   — the Illuminate Request
    // $ctx->user      — authenticated user (Authenticatable|null)
    // $ctx->form      — array<string, mixed>  (needs: ['form'])
    // $ctx->row       — array<string, mixed>  (needs: ['row'])
    // $ctx->selection — list<int|string>      (needs: ['selection'])
    // $ctx->records() — Builder: the selection on the table's own query (bulk actions only)
    // $ctx->allMatching — bool: the user picked every row matching the table's state
    // $ctx->params    — array<string, string> (route params, always present)
}, needs: ['row'])
```

The `needs` array on `handle()` tells the HTTP layer which payload sources to populate.
Declare only what you use; unpopulated sources arrive as empty arrays.

Route params (`$ctx->params`) come from the page URL and are always present —
they are derived server-side and trusted over anything the client sends.

**Delete action with row context** (from `apps/demo/app/Admin/Pages/PostsIndexPage.php`):

```php
$s->action('delete')->label('Delete')->color('danger')
    ->confirm('Delete post?', 'This cannot be undone.')
    ->handle(function (ActionCtx $ctx): Effects {
        Post::whereKey($ctx->key())->delete();

        return Effects::make()->notify('Post deleted')->refreshTable('posts');
    }, needs: ['row'])
```

**Bulk action with selection** (from `apps/demo/app/Admin/Pages/PostsIndexPage.php`):

```php
$s->action('delete-selected')->label('Delete selected')->color('danger')
    ->confirm('Delete selected posts?', 'This cannot be undone.')
    ->handle(function (ActionCtx $ctx): Effects {
        $count = Post::whereKey($ctx->selection)->delete();

        return Effects::make()
            ->notify("Deleted {$count} post(s)")
            ->refreshTable('posts');
    }, needs: ['selection'])
```

**All matching rows.** Once every row on the page is checked and the table has more,
the bulk bar offers "Select all 1240". Picked, the next bulk action runs on every row
the table's tab, search, column search and filters match, not just the page. Nothing
to opt into: `$ctx->selection` then holds every matching key, so a
`whereKey($ctx->selection)` handler like the one above keeps working, and
`$ctx->allMatching` tells the two apart. For a large table prefer `$ctx->records()`:
the table's own query narrowed to the selection (the checked keys, or the filtered
query), so the work is one statement instead of a key list:

```php
$s->action('archive-selected')->label('Archive')
    ->handle(function (ActionCtx $ctx): Effects {
        $count = $ctx->records()->update(['archived' => true]);

        return Effects::make()->notify("Archived {$count} post(s)")->refreshTable('posts');
    }, needs: ['selection'])
```

`records()` exists only for an action in a table's `bulkActions()` (a group, a dropdown
or a bulk modal's submit included); elsewhere it throws. In PHP the all-matching keys are
read on first access to `$ctx->selection`, with the table's filters, so a handler that
needs them and also writes through `records()` reads `$ctx->selection` first: once the
write moves rows out of the tab or filter, a later read misses them. The offer needs a row total, so
a `simplePagination()` or embedded table has none. Node: `ctx.records<Q>()` returns your
driver's query, `ctx.allMatching` the flag. Testing: `callAction()` and `openAction()`
name the table, so a handler over `records()` runs under test.

---

## Worked example

The following is the settings page from `apps/demo/app/Admin/Pages/SettingsPage.php`,
a complete page with nav registration, a form, pre-filled record, and an `onSubmit`
handler that persists the data and notifies the user.

```php
use App\Models\Setting;
use Tbtop\Admin\Actions\ActionCtx;
use Tbtop\Admin\Actions\Effects;
use Tbtop\Admin\Dsl\Color;
use Tbtop\Admin\Dsl\Node;
use Tbtop\Admin\Dsl\S;
use Tbtop\Admin\Pages\Page;

class SettingsPage extends Page
{
    public static function path(): string
    {
        return 'settings';
    }

    public static function nav(): ?array
    {
        return ['group' => 'System', 'label' => 'Site settings', 'order' => 1];
    }

    public function title(): string
    {
        return 'Site settings';
    }

    public function view(S $s): Node
    {
        $settings = Setting::firstOrCreate([]);

        return $s->stack([
            $s->displayText('Site Settings')->variant('heading'),
            $s->displayText('Manage your site configuration below.')->variant('muted'),
            $s->displayAlert('Changes are applied immediately after saving.')
                ->title('Heads up')
                ->color(Color::Info),
            $s->displayDivider(),
            $s->form('settings', [
                $s->section(['title' => 'Site'], [
                    $s->text('site_name')->label('Site name')->required()->rules('max:200'),
                    $s->text('tagline')->label('Tagline'),
                ]),
                $s->section(['title' => 'Operations'], [
                    $s->boolean('maintenance_mode')->label('Maintenance mode')->rules('boolean'),
                    $s->number('max_upload_mb')->label('Max upload (MB)')
                        ->set('min', 0)->set('step', 1)
                        ->required()->rules('integer|min:0'),
                    $s->date('launch_date')->label('Launch date')->rules('nullable|date'),
                ]),
                $s->actionsRow([
                    $s->action('save')->label('Save')->color('primary')
                        ->keybinding('mod+s')->submit(),
                ]),
            ])
                ->record($settings->toArray())
                ->onSubmit(function (ActionCtx $ctx): Effects {
                    Setting::firstOrCreate([])->update($ctx->form);

                    return Effects::make()->notify('Saved');
                }),
        ]);
    }
}
```

For a table-based page (index with row/bulk actions, filters, and tabs), see
`apps/demo/app/Admin/Pages/PostsIndexPage.php`. For a form with route params,
delete actions, and redirect effects, see `apps/demo/app/Admin/Pages/PostEditPage.php`.
