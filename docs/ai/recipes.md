# Composition Recipes

> Back to [./README.md](./README.md)

Before concluding a feature is missing, check here — many Filament-named features compose
from existing primitives.

**Every recipe in this file is verified against source.** Unverified ideas that cannot be
confirmed to work today live in the [Not yet expressible](#not-yet-expressible) section and
are never presented as working recipes. If you think you need something not listed here,
check [./authoring-pages.md](./authoring-pages.md) and [./fields.md](./fields.md) before
concluding a new primitive is needed.

---

## Recipe 1 — Relation managers (manage rows related to a record)

**What Filament calls it:** a Relation Manager — a tab on the edit page that lists related
rows and lets you add, edit, or delete them inline.

**How it works here:** a page's `view()` may contain more than one `$s->table(...)` call.
Each table is an independent, fully-featured data block with its own query, columns, row
actions, and bulk actions. On a record's edit page, place the record form first, then one or
more tables scoped to the related rows via `->query()`.

### Proof that N tables render

`apps/demo/app/Admin/Pages/PostsIndexPage.php` renders **two tables on one page** — a
`posts` table followed by a `users` table — both wired through
a single `$s->stack([...])` call. The maintainer has manually confirmed that both tables
render and function. Note: the second table in that file has wrong columns for the `User`
model (a known bug in the demo) — it is cited here only as proof of the N-table mechanism,
not as a clean column example.

### The relation-manager shape (illustrative — scope the query to your parent record)

On a record edit page, call `$s->form(...)` for the parent record, then `$s->table(...)`
for each relation you want to manage:

```php
public function view(S $s): Node
{
    $record = Post::findOrFail(request()->route('post'));

    return $s->stack([
        $s->form('post', [...]),   // parent record form

        // "Relation manager" — a table scoped to the parent record
        $s->table('comments')
            ->query(fn () => $record->comments()->getQuery())
            ->columns([
                Column::make('body')->label('Comment')->kind('text'),
                Column::make('created_at')->label('Posted')->date('Y-m-d'),
            ])
            ->rowActions([
                $s->action('delete')->label('Delete')->color('danger')
                    ->confirm('Delete comment?', 'This cannot be undone.')
                    ->handle(function (ActionCtx $ctx): Effects {
                        Comment::whereKey($ctx->key())->delete();
                        return Effects::make()
                            ->notify('Comment deleted')
                            ->refreshTable('comments');
                    }, needs: ['row']),
            ])
            ->bulkActions([
                $s->action('delete-selected')->label('Delete selected')
                    ->color('danger')
                    ->handle(function (ActionCtx $ctx): Effects {
                        Comment::whereKey($ctx->selection)->delete();
                        return Effects::make()
                            ->notify('Comments deleted')
                            ->refreshTable('comments');
                    }, needs: ['selection']),
            ]),
    ]);
}
```

The key methods are verified in source:

- `->query(Closure $query)` — inherited from `packages/php/src/Dsl/Concerns/HasServerQuery.php`,
  not declared on `TableBuilder` itself; the closure returns any Eloquent builder, including
  a relation query from a loaded record.
- `->rowActions(array $actions)` — `packages/php/src/Dsl/TableBuilder.php`.
- `->bulkActions(array $actions)` — `packages/php/src/Dsl/TableBuilder.php`.

This snippet is illustrative. No demo page wires a real relation yet (maintainer decision for
this wave) — but the primitives that make it work are confirmed present and functional.

See [./authoring-pages.md](./authoring-pages.md) for the full `TableBuilder` surface, and
[./wiring.md](./wiring.md) for how table data endpoints are called.

---

## Recipe 2 — Infolist / read-only detail view (static content)

**What Filament calls it:** an Infolist — a display-only view of a record's fields.

**What exists today:** The DSL has a set of static display blocks that can compose a
read-only page. A page whose `view()` returns only display blocks (no form) is a working
pattern today.

Available display primitives (all in `S.php`, confirmed):

| Method | Kind on wire | Use |
|---|---|---|
| `$s->displayText($content)->variant('heading')` | `displayText` | Section headings (variants: `heading`, `subheading`, `body`, `muted`) |
| `$s->displayText($content)` | `displayText` | Body copy |
| `$s->displayHtml($rawHtml)` | `displayHtml` | Pre-rendered HTML, sanitized (`->trusted()` to skip) |
| `$s->markdown($content)` | `displayHtml` | Markdown converted server-side to HTML |
| `$s->displayAlert($message)` | `displayAlert` | Callout / info box |
| `$s->displayDivider()` | `displayDivider` | Visual separator |
| `$s->displayValue($value)->badge([...])` | `displayValue` | One value rendered as badge / boolean-icon / icon / money / date / datetime / number (mirrors the table `Column` kind-model) |
| `$s->displayImage($url)` | `displayImage` | Full-size image (`->alt()`/`->caption()`) or a file-download link (`->asLink()`) |
| `$s->displayRichtext($state)` | `displayRichtext` | Read-only render of a stored Lexical `SerializedEditorState` |
| `$s->displayKeyValue($map)` | `displayKeyValue` | `<dl>` map of key/value pairs |

Example — a record detail page (the demo's `RecordDetailPage` is the full version):

```php
public function view(S $s): Node
{
    $order = Order::findOrFail(request()->route('order'));

    return $s->stack([
        $s->displayText("Order #{$order->id}")->variant('heading'),
        $s->section(['title' => 'Summary'], [
            $s->displayValue($order->status)->badge(['paid' => ['label' => __('Paid'), 'color' => Color::Success]]),
            $s->displayValue($order->shipped)->boolean(),
            $s->displayValue($order->total_cents)->money('USD'),
            $s->displayValue($order->placed_at)->date('Y-m-d'),
        ]),
        $s->displayImage($order->cover_url)->alt('Cover'),
        $s->displayRichtext($order->notes),
        $s->displayKeyValue(['SKU' => $order->sku, 'Weight' => $order->weight]),
    ]);
}
```

**This replaces the old "infolist" gap.** The display-value family (`displayValue` +
`displayImage`/`displayRichtext`/`displayKeyValue`, M-96) covers field-driven detail by a
deliberate *author-renders-directly* model: you hold the record and pass each value to a
block, rather than declaring `TextEntry::make('title')` bindings. There is intentionally no
binding/resolution layer — the author owns the data access, the block owns the rendering.
`displayValue` reuses the table column's date/number/money formatting (via `KindFormat`),
so a value formats identically in a cell and a detail view.

---

## Recipe 3 — Soft-delete table

**What Filament calls it:** soft-delete support built into the Resource — trashed filter,
restore action, force-delete action, automatic scoping.

**What exists today:** the `->softDeletes($s, Model::class)` macro on `TableBuilder` ships
this — active/trashed/all tabs plus restore/forceDelete row and bulk actions. See the
"Soft-delete macro" section in [./authoring-pages.md](./authoring-pages.md). The hand-rolled
version below is kept to show how it composes from `->query()` + row/bulk actions; reach for
the macro in real code.

The three pieces you wire yourself:

1. **`->query()` with `withTrashed()` or `onlyTrashed()`** — scope is yours to control.
2. **A filter** that toggles between active / trashed / all (using a `Boolean` or `Select`
   filter with a `filterUsing()` closure).
3. **Row actions** for restore (`$record->restore()`) and force-delete
   (`$record->forceDelete()`).

```php
// Illustrative — not yet a demo page; primitives are confirmed
$s->table('posts')
    ->query(fn () => Post::withTrashed())
    ->filters([
        Boolean::make('trashed')
            ->label('Show trashed')
            ->filterUsing(fn ($q, $v) => $v ? $q->onlyTrashed() : $q->withoutTrashed()),
    ])
    ->rowActions([
        $s->action('restore')->label('Restore')
            ->handle(function (ActionCtx $ctx): Effects {
                Post::withTrashed()->whereKey($ctx->key())->restore();
                return Effects::make()->notify('Restored')->refreshTable('posts');
            }, needs: ['row']),
        $s->action('force-delete')->label('Delete permanently')->color('danger')
            ->confirm('Permanently delete?', 'This cannot be undone.')
            ->handle(function (ActionCtx $ctx): Effects {
                Post::withTrashed()->whereKey($ctx->key())->forceDelete();
                return Effects::make()->notify('Deleted')->refreshTable('posts');
            }, needs: ['row']),
    ])
```

**The caveat:** this requires the model to use `SoftDeletes`. All primitives used here are
confirmed in source (`->query()`, `->filters()`, `->rowActions()`, `->bulkActions()`). The
`->softDeletes()` macro wires all three automatically; the above is the hand-rolled
equivalent, kept for understanding how it composes.

---

## Recipe 4 — Dashboard widgets / stats overview

**What Filament calls it:** Dashboard widgets — stat cards, charts.

**Status: done.** `S.php` exposes `$s->stat()` and `$s->chart()`. These are fully wired
and documented under the authoring surface. No recipe needed here beyond the pointer.

See [./authoring-pages.md](./authoring-pages.md) for `stat()` and `chart()` options (value,
delta, sparkline, icon, color; line/bar/area/pie/donut chart types with runtime params).

---

## Recipe 5 — Full CRUD resource family (create → index → edit → soft-delete)

**What you want:** the four pages that make up a typical resource — a create form, an
index table, an edit form, and trashed-row management.

Generate the family from the model's table with `php artisan make:tbtop-resource Post`
(flags in [wiring.md](./wiring.md#artisan-commands)): it writes `app/Admin/Pages/Posts/`
with `IndexPage`, `CreatePage`, `EditPage` and a shared `PostFormFields` trait, which you
then own and edit.

For a hand-written reference, the demo's `Post` resource is the complete, running
version and cannot drift from the code:

- [`PostCreatePage`](../../apps/demo/app/Admin/Pages/PostCreatePage.php) — a form whose
  `onSubmit` returns a redirect **string** instead of `Effects`, landing on the new
  record's edit page.
- [`PostsIndexPage`](../../apps/demo/app/Admin/Pages/PostsIndexPage.php) — the table, its
  row actions and the `softDeletes()` macro.
- [`PostEditPage`](../../apps/demo/app/Admin/Pages/PostEditPage.php) — the edit form and
  its record binding.
- [`Concerns/PostFormFields`](../../apps/demo/app/Admin/Pages/Concerns/PostFormFields.php)
  — the field list both forms share, including `translatable()` usage.

The `softDeletes()` macro prepends Active / Trashed / All tabs and appends restore +
force-delete actions (row and bulk); full behavior in the `softDeletes()` section of
[authoring-pages.md](./authoring-pages.md).

---

## Recipe 6 — Modal action with a query (load / save round-trip)

**What you want:** an edit-in-place modal that **preloads** the row's current values into a
form, then **saves** them back — without navigating to a separate page. The `EditAction`
preset wires the modal, the preload query, and the inner Save/Cancel buttons for you.

The two closures you supply are the round-trip:

- **`loadUsing`** runs when the modal opens. Its returned array keys **must match the form
  field names** — that is how the form prefills.
- **`saveUsing`** runs on Save. Return `Effects` to control the toast/refresh, or return
  `void` to accept the preset's default tail (notify + closeModal + refreshTable).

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
            ->rules('nullable|date')
            ->hiddenIf('published', '=', false),
    ]),
    loadUsing: fn (ActionCtx $ctx): array => Post::query()
        ->whereKey($ctx->key())
        ->firstOrFail()
        ->only(['published', 'published_at']),
    saveUsing: function (ActionCtx $ctx): Effects {
        Post::whereKey($ctx->key())->update([
            'published' => (bool) ($ctx->form['published'] ?? false),
            'published_at' => $ctx->form['published_at'] ?? null,
        ]);

        return Effects::make()
            ->notify('Publication updated')
            ->closeModal()
            ->refreshTable('posts');
    },
)->label('Publication')->hiddenIf('published', '=', false)
```

Notes copied from the working page:

- The `form` argument holds **fields only** — `EditAction` appends the inner Save+Cancel
  `actionsRow` itself. Do not add your own.
- `loadUsing` returns `->only(['published', 'published_at'])`; those keys line up exactly
  with the two field names. A missing key just leaves that field at its default.
- The return value of `EditAction::make()` is still a chainable `ActionBuilder` — the demo
  chains `->label('Publication')->hiddenIf(...)` to relabel and hide it on drafts.
- For error handling, throw inside `saveUsing` (a `ValidationException` surfaces as field
  errors; any other throw becomes a server error toast). The preset does not swallow it.

---

## Recipe 7 — Inline-editable column (toggle + onSave)

**What you want:** edit a cell value directly in the table — flip a boolean, change a
select — without opening a form. Mark the column editable (`toggle()` for a boolean,
`textInput()` for text, `selectColumn()` for a select) and give it an `onSave` closure.

The `onSave` closure is special: it receives the **resolved model** and the **new value**,
not an `ActionCtx`. It runs the persistence and returns `Effects`.

```php
// apps/demo/app/Admin/Pages/PostsIndexPage.php
Column::make('published')
    ->label('Published')
    ->toggle()
    ->onSave(function (Post $post, bool $value): Effects {
        $post->update([
            'published' => $value,
            'published_at' => $value ? now() : null,
        ]);

        return Effects::make()
            ->notify($value ? 'Post published' : 'Post unpublished')
            ->refreshTable('posts');
    }),
```

Notes:

- `toggle()` sets `kind = 'boolean'` and marks the column inline-editable in one call. For
  text use `textInput()`, for a static select use `selectColumn()->options([...])`, for a
  number use `numberInput()->step('0.01')` — add `suffix('USD')` (or `prefix('$')`) for the
  unit; the cell shows the stored value raw so the editor can round-trip it. `money()` stays
  output-only.
- `onSave` is **required** on an editable column — omit it and the cell has nowhere to
  persist. The closure's first parameter is type-hinted to your model; the framework
  resolves the row to a model instance before calling it.
- Add `->rules('...')` on the column to validate the new value server-side before `onSave`
  runs — same Laravel rules as a form field.

---

## Recipe 8 — Theming and appearance

**What Filament calls it:** `->colors()`, `->font()`, `->brandLogo()`, `->favicon()`,
`->maxContentWidth()` on the panel. `brandLogo()` / `favicon()` exist here under the same names.

**How it works here:** tbtop renders on **shadcn theme tokens** (the `--background` /
`--primary` / `--radius` … CSS variables) and **shadcn style presets** (the component
shapes). So you theme the whole admin the shadcn way: **pick the style on the panel and
edit the tokens in your app CSS**, not through a PHP color API. There is deliberately no
`->colors()` method — a runtime-injected `<style>` would only add a flash of the default
theme; the CSS file is the single source of truth.

### Apply a shadcn preset from ui.shadcn.com/create

A create preset is two things, and tbtop takes each where it belongs:

| Preset part | Where it goes in tbtop |
|---|---|
| **Style** (Vega, Nova, Maia, Lyra, Mira, Luma, Sera, Rhea) — sizes, spacing, radii, shadows | `->stylePreset('lyra')` on the panel (default `vega`) |
| **Theme** — base color, theme color, chart color, radius, menu accent | the `:root` / `.dark` token blocks in your admin CSS |
| **Font** / heading font | `--font-sans` / `--font-heading` in `:root`, plus the font's own `@import` |
| Icon library, menu color | not supported — the admin uses lucide and the default menu color |

**1. Style.** Pick the same style on the panel and put its scope class on `<html>` in the
root Blade (`admin:install` writes this line for you):

```php
return $panel->stylePreset('lyra');
```

```blade
<html class="… {{ \Tbtop\Admin\Panels\CurrentPanel::current()?->stylePresetClass() }}">
```

The client also sets the class after mount, so a missing Blade line only costs a first
unstyled paint. `@tbtop/inertia-admin/styles.css` ships all eight styles; to ship one,
import `@tbtop/inertia-admin/styles/lyra.css` instead and keep `->stylePreset()` on the
same name.

**2. Theme and font.** Copy the generator's `:root` and `.dark` blocks into the CSS your
admin entry loads **after** the package styles (in the demo: `apps/demo/resources/css/themes/`,
imported at the end of `resources/js/admin.tsx`):

```css
:root {
  --radius: 0.625rem;
  --font-sans: "Geist Variable", sans-serif;
  --primary: oklch(0.205 0 0);
  /* …rest of the preset… */
}
.dark {
  --primary: oklch(0.922 0 0);
  /* …rest of the preset… */
}
```

Paste only the value blocks — drop the generator's `@theme inline` lines (they are already
present). Font tokens go in `:root`, not `@theme`: the package compiles its own stylesheet,
so only a runtime variable reaches it. tbtop writes its dark tokens under `.dark` (not
`html.dark`), so a pasted `.dark` block overrides cleanly in both modes.

### Customizing on top of a preset

The preset is a starting point; every layer of it stays overridable:

- **Tokens and Tailwind theme variables** (`--primary`, `--spacing`, `--radius`, …) — the
  preset only reads them.
- **One element** — a utility in `className` wins: presets sit in the `components` cascade
  layer, below `utilities`.
- **One component everywhere** — any unlayered rule in your CSS beats the preset, e.g.
  `.cn-button { border-radius: 9999px; }`. The `cn-*` names are upstream shadcn's.

### Appearance knobs (the parts CSS can't express)

Five knobs live on `PanelConfig` because they drive client behavior or layout, not tokens:

```php
// apps/demo/app/Admin/AdminPanel.php
return $panel
    ->maxContentWidth('7xl')        // center page content (Tailwind max-w token)
    ->darkMode(true)                // false hides the theme toggle; shell stays light
    ->defaultThemeMode('system')    // initial theme when the visitor has no saved choice
    ->density('compact')            // tighter control heights, spacing, sidebar
    ->stylePreset('vega');          // shadcn create style, see above
```

- `maxContentWidth($token)` — `sm`…`7xl`, `full`, or `prose`; omit for full-bleed.
- `darkMode(false)` — removes the light/dark/system toggle and forces light (colors still
  come from your CSS).
- `defaultThemeMode($mode)` — `light` | `dark` | `system`, applied when there is no
  `tbtop_theme` cookie yet. To also kill the first-paint flash, mirror it in your root
  Blade's inline theme script (the host owns that `<head>`).
- `density($mode)` — `default` | `compact`; `compact` tightens control heights, spacing
  and the sidebar width. Any other value throws `InvalidArgumentException`.

All five serialize **sparsely** into the `tbtop.appearance` shared prop — a knob left at
its default is omitted from the wire entirely, so an empty `appearance` is normal.

### Environment indicator

`->environmentIndicator()` puts the app environment in a colored badge at the start of the
shell header and paints a thin strip along the top edge, so nobody edits staging thinking
it is production. It is off until you call it, and hidden in `production` by default.

```php
return $panel->environmentIndicator();             // "Local" green, "Staging" amber, …

return $panel->environmentIndicator([
    'staging' => 'danger',                         // recolor
    'qa' => ['label' => 'QA', 'color' => 'info'],  // relabel an unknown environment
    'local' => false,                              // hide one
    'production' => 'danger',                      // listing production shows it
]);

return $panel->environmentIndicator(              // full control, called per request
    fn (): ?array => config('app.preview') ? ['label' => 'Preview', 'color' => 'info'] : null,
);
```

- The environment is `app()->environment()`; the default label is its name capitalized.
- Default colors: `local`/`development`/`dev` success, `testing`/`test` info,
  `staging`/`stage` warning, anything else gray. Colors are the badge names (`gray`,
  `primary`, `success`, `warning`, `danger`, `info`) or one added with `registerTableColor()`.
- A closure may return only `label` or only `color`; the other falls back to the default.
  Return `null` to hide the indicator for that request.
- The badge is added in front of whatever the header renders, including a custom `Chrome`
  or a React `header` slot. It ships as the `tbtop.environment` shared prop
  (`$defs/environmentIndicator`, `null` when hidden).

### Brand name, logo and favicon

```php
return $panel
    ->brand('Acme')                                    // name in the logo block; the logo's alt text
    ->brandLogo(asset('images/logo.svg'))              // image instead of the name
    ->darkModeBrandLogo(asset('images/logo-dark.svg')) // optional, swapped in while dark
    ->brandLogoHeight('2rem')                          // px/rem/em; default 1.5rem
    ->favicon(asset('favicon.svg'));                   // tab icon on every panel page
```

- URLs are used as given: pass `asset()` for a file in `public/`, or any absolute URL.
- The logo replaces the brand name in the stock `logo` chrome block and keeps linking to the
  panel root. The dark variant is chosen by the `.dark` class on `<html>`, so it follows a
  theme flip without a reload. `darkModeBrandLogo()` alone changes nothing.
- In the `rail-sidebar` rail the logo is fitted into the same square as the first letter;
  a square mark reads best there. A client `logo` slot still replaces everything.
- `brandLogoHeight()` throws `InvalidArgumentException` for anything but a px, rem or em length.
- `favicon()` is added through Inertia's `<Head>` (key `favicon`), like the page title, so each
  panel can carry its own. A panel without one leaves the root Blade's icon alone; keep a
  `<link rel="icon">` there if you want an icon before the client boots.
- Both ship as shared props: `tbtop.brandLogo` (`$defs/brandLogo`, `null` when unset) and
  `tbtop.favicon` (`null` when unset).

---

## Recipe 9 — Navigation configuration

**What Filament calls it:** `navigationParentItem()` (nested sidebar items), custom
`NavigationItem`s not tied to a resource, and profile-menu items.

**How it works here:** three independent mechanisms, all resolved by
`Tbtop\Admin\Navigation\NavBuilder` and rendered by the same nav components as
page-derived items. Grouping, sections and the choice of navigation layout
(`sidebar` / `topbar` / `topbar-sidebar` / `rail-sidebar`, set by `PanelConfig::navigation()`)
are covered at the end of this recipe.

### Nested nav (a page under another page)

A page's `nav()` array takes a `parent` key pointing at another `nav()`-eligible page class
in the same panel. `NavBuilder::build()` (`packages/php/src/Navigation/NavBuilder.php`)
nests it under the parent's item instead of listing it at the group's top level:

```php
// apps/demo/app/Admin/Pages/SettingsGeneralPage.php
public static function nav(): ?array
{
    return ['group' => 'System', 'label' => 'General', 'order' => 1, 'parent' => SettingsPage::class];
}
```

Two safety rules enforced at build time, not render time — a broken reference fails the
same way for every visitor rather than silently vanishing for some:

- **Unknown or cyclic `parent`** — a `parent` outside the panel's nav-eligible page set, or a
  parent cycle, throws `InvalidArgumentException`/`LogicException`
  (`NavBuilder.php` — `assertValidParents`).
- **Gated-out parent** — if the current user's gate fails the parent's `can()` but passes the
  child's, the child promotes to its own group's top level instead of disappearing
  (`NavBuilder.php`).

The client (`packages/client/src/app/navGroupSection.tsx`, `NavItemNode`) renders a
leaf item as a plain link; a parent (has `children`) renders its own link plus a chevron
that expands to indented children — the same collapse affordance as a group header. The
topbar layout nests the same way via a `DropdownMenuSub` (`navGroupDropdown.tsx`).

### Custom nav items (no page)

`PanelConfig::navigationItems()` (`packages/php/src/Panels/PanelConfig.php`) adds
entries — typically external links — merged into the built tree alongside
page-derived items and grouped by label the same way `navigationGroups()` matches groups.
Built from `Tbtop\Admin\Navigation\NavItem`, which has no page class. It is shown to
everyone unless `->can($gate)` names a gate, checked per request like `Page::can()`; pass a
page's own `SomePage::can()` to hide a link the user could not open. The same applies to
user-menu items.

```php
// apps/demo/app/Admin/AdminPanel.php
->navigationItems([
    NavItem::make('Documentation')->url('https://github.com/DiVotek/tbtop')
        ->icon('globe')->group('Resources')->openUrlInNewTab(),
])
```

### User-menu items (profile dropdown)

`PanelConfig::userMenuItems()` (`PanelConfig.php`) takes the same `NavItem` links,
rendered in the profile dropdown between the identity header and the fixed theme/locale/logout
controls (`packages/client/src/app/ProfileDropdown.tsx`). Link-only — no server
closure — because chrome trees are page-independent, with no per-request endpoint for a
closure to resolve against (the same constraint `NotificationAction` has):

```php
// apps/demo/app/Admin/AdminPanel.php
->userMenuItems([
    NavItem::make('API Tokens')->url('/admin/api-tokens')->icon('key'),
])
```

### Group ordering

`navigationGroups()`'s declaration order controls the group order in the built tree — a
group not mentioned there keeps its first-seen (page-registration) order and sorts after
every declared group (`NavBuilder.php`, `assemble()`). Per-group icon/collapsible
metadata is matched by label the same way.

### Sections inside a group

`NavGroup::make('sales')->sections(['work' => fn () => __('Work'), 'reports' => 'Reports'])`
declares plain, non-collapsible headings inside a group; a page opts in with
`nav()['section'] => 'work'`, a custom item with `NavItem::...->section('work')`. Inside the
group, unsectioned items come first without a heading, then declared sections in
declaration order, then undeclared keys in first-seen order (labelled by the key). A section
with no visible items renders no heading. `section` is ignored on a nested child (it
follows its parent — unless a gated-out parent promoted it to top level), on ungrouped
items, and in the user menu. Headings render in every navigation layout: inside the
sidebar group, and as menu labels in topbar and rail dropdowns.

### Group description

`NavGroup::make('sales')->description(fn () => __('Deals, tasks and reports'))` adds one muted,
truncated line under the group's title — what the group is for, not another heading. It
renders in every layout: under the title in the rail-sidebar column, under the heading in the
sidebar (also while the group is collapsed), and as the first line of a topbar or rail
dropdown. Pass a Closure for request-time translation, as with `label()`.

### Rail + sidebar layout

`->navigation('rail-sidebar')` shows each nav group as an icon with its label under it in a
narrow rail and lists only the active group's items (with sections, badges and `parent`
nesting) beside it. A label too long for the rail is truncated and repeated in a tooltip. A rail icon
opens the group's first internal, same-tab item, so a group holding only external or new-tab
links gets no icon. Ungrouped items live under a Home icon, and a group without `icon()` shows
its label's first letter. Group `collapsible`/`collapsed` have no effect here. On a page the
sidebar cannot list — a route-param record page, or one whose URL sits under no nav item —
declare `nav(): ['group' => 'orders']` so the rail keeps that group active. On mobile the
burger drawer shows the same icon-and-label entries in a row that swaps the list below
without navigating, and restarts from the page's group each time it opens. The active group
resolves by the longest nav-item URL matching the current URL, then the page's `nav()` group
(the `navGroup` page prop), then the last group a URL or `nav()` resolved on this panel (kept in `localStorage`),
then the first rail group. In the rail the stock `logo` block shows the brand's first letter,
since a brand name would not fit the narrow column; a client `logo` slot still replaces it.
The demo panel switches layouts per session with `?nav=rail-sidebar` (or any other layout).

### Ungrouped items

A page whose `nav()` omits `group` (or a `NavItem` without `->group()`) is **not** put in a
default group. All such items form one ungrouped bucket that ships as `group: null` and
renders without a heading and without the group indent — sidebar links at the level of the
other groups' headings, inline links in the topbar, icon-only links in the collapsed rail,
a Home icon (label `nav.home_entry`) in the `rail-sidebar` layout, and no group label in the command palette. The bucket has no `navigationGroups()` entry, so
it always renders first, ahead of every declared and undeclared group. Use it
for a Dashboard-style entry that should not sit under a "General" label; a page that wants
a heading declares `'group' => 'General'` (and may label it via `NavGroup::make('General')`).

---

## Recipe 10 — Form-aware custom block (live client-side computation)

**What it covers:** live derived UI over *unsaved* form values — a price subtotal that
updates as the manager edits repeater rows, a character counter, a computed preview —
without a server round-trip per keystroke.

**How it works here:** `useNearestFormController()` is exported from
`@tbtop/inertia-admin`. A block registered via `registerBlock` and rendered inside a form
subtree reads the live form state through it (`data`, `isDirty`, `set`, …). Server-known
inputs for the formula (rates, tariffs) go into the block's options at page assembly.

```tsx
import { registerBlock, useNearestFormController } from "@tbtop/inertia-admin";

function Subtotal({ options }: { options: { rate: number } }) {
	const ctrl = useNearestFormController();
	const rows = Array.isArray(ctrl?.data.options) ? ctrl.data.options : [];
	const sum = rows.reduce((acc, r) => acc + Number((r as { price?: unknown }).price ?? 0), 0);
	return <output>{sum + options.rate}</output>;
}

registerBlock<"app:subtotal", { rate: number }>({
	kind: "app:subtotal",
	behavior: "leaf",
	render: Subtotal,
});
```

```php
$s->form('booking', [
    $s->repeater('options')->fields([...]),
    new Node('app:subtotal', ['rate' => $tariff->daily_rate]),
]);
```

The preview is UX-only — the authoritative total is computed server-side on submit, same
trust model as the client zod mirror. When the computation needs *server* rules over the
rows, that is the "collection deps for liveRegion" backlog item, not this recipe.

Verified by `packages/client/src/structure/formContext.test.tsx`.

---

## Recipe 11 — Action over unsaved form values (save + generate)

**The trap:** an in-page action (e.g. *Generate contract*) resolves the record from route
params — it runs against the last *saved* state. With a dirty form, the manager gets a
document built from stale data, silently.

**How it works here:** an action inside a form subtree may declare `needs: ['form']`. The
client then sends the current (unsaved) form values as `payload.form`; the server validates
them against the enclosing form's rules before the handler runs (`ActionController` mirrors
`FormSubmitController`; invalid input surfaces as inline field errors, not a toast). The
handler receives them via `$ctx->form`:

```php
$s->action('generateContract')
    ->label('Generate contract')
    ->handle(function (ActionCtx $ctx) {
        $booking = Booking::findOrFail($ctx->params['id']);
        $booking->update($ctx->form);          // persist first — the document
        ContractPdf::generate($booking);       // must match screen AND database
        return Effects::make()->notify('Contract generated');
    }, needs: ['form']);
```

Two rules make this pattern sound:

- **Persist before deriving.** Generating from fresh values without saving them would
  produce a document that disagrees with the database — worse than the stale-data trap.
  One click means "save, then generate".
- **Placement matters.** `payload.form` is only validated and delivered for actions
  *inside* the form's subtree (`ActionFormRules::enclosingFormName`). A header action
  outside the form receives nothing.

---

## Recipe 12 — Notify a user from an action handler

**What Filament calls it:** `Notification::make()->sendToDatabase($user)` inside an action.

Same here: the notification builder is plain Laravel, so call it inside any `handle()` /
`onSubmit` / preset closure and still return `Effects` for the actor's own feedback. A
modal that collects input is `EditAction` territory — it appends the inner Save/Cancel row
that actually submits the form. A hand-rolled `->modal(form)` needs its own inner action
inside the form: either a `handle()` action, or a `submit()` action whose form `onSubmit`
returns `Effects` — `->notify()->closeModal()->redirect($sameUrl)` arrives as Inertia flash
and `closeModal` closes the topmost open modal. (`->modal()` and `->handle()` on the
*same* builder are two specs and throw.)

```php
EditAction::make(
    $s,
    name: 'reassign',
    title: 'Reassign task',
    form: $s->form('reassign', [
        $s->relation('assignee_id')->label('Assignee')->searchable()
            ->query(fn (array $deps) => User::query())->required(),
    ]),
    // Table rows carry only declared columns; read the rest from the record.
    loadUsing: fn (ActionCtx $ctx): array => [
        'assignee_id' => Task::query()->whereKey($ctx->key())->value('assignee_id'),
    ],
    saveUsing: function (ActionCtx $ctx): Effects {
        $task = Task::query()->whereKey($ctx->key())->firstOrFail();
        $task->update(['assignee_id' => $ctx->form['assignee_id']]);

        Notification::make()->title("Task #{$task->id} assigned to you")->info()
            ->actions([NotificationAction::make('Open')->url("/admin/tasks/{$task->id}")])
            ->sendToDatabase($task->assignee);

        return Effects::make()->notify('Reassigned')->closeModal()->refreshTable();
    },
)->label('Reassign');
```

`sendToDatabase()` accepts a notifiable model, a collection or an array (it wraps
`Notification::send`). The bell in the chrome (`$s->notifications()`) picks it up on the
next poll. Notification actions are links only — no closures survive storage.

---

## Recipe 13 — Detail page: tabs beside a side column

**What Filament calls it:** a form with tabs and a sticky "summary" aside.

`$s->aside()` is a fixed-width (`w-80`) column that only makes sense as a sibling inside a
`row()`/`flex()`; it does **not** stick on scroll. In a `row()` it stacks under the main column
below `md`. Fields inside a non-active tab stay part
of the form — they still submit, and a validation error on one switches the tabs to the
failing tab automatically.

```php
public function view(S $s): Node
{
    $product = Product::findOrFail(request()->route('product'));

    return $s->form('product', [
        $s->row([
            $s->tabs([
                ['label' => 'General', 'children' => [$s->text('title'), $s->number('price_cents')]],
                ['label' => 'Media', 'children' => [$s->upload('gallery')->multiple()]],
            ]),
            $s->aside([
                $s->section(['title' => 'Summary'], [
                    $s->displayValue($product->price_cents)->money('USD'),
                    $s->displayValue($product->status)->badge([
                        'draft' => ['label' => __('Draft'), 'color' => Color::Gray],
                        'published' => ['label' => __('Published'), 'color' => Color::Success],
                    ]),
                ]),
            ]),
        ]),
        $s->actionsRow([FormActions::save($s)]),
    ])->record($product->toArray())->onSubmit(fn (ActionCtx $ctx) => '/admin/products');
}
```

For a summary that must follow the form as the user types, put a `liveRegion()` in the
aside instead of static `displayValue()` blocks (scalar deps only — see
[authoring-pages.md](./authoring-pages.md#data-builders)).

---

## Not yet expressible

These Filament features do not compose today. Do NOT attempt to fake them with existing
primitives — the result will be incomplete or broken.

| Feature | Why it does not compose |
|---|---|
| ~~Relation managers with inline editing~~ | **This composes now.** `EditAction::make($s, $form, $loadUsing, $saveUsing)` is the convention — a modal form on a relation row action, loaded via the action-data endpoint and saved through `$saveUsing`. See Recipe 6. For a single cell, `Column::textInput()/toggle()/selectColumn()` + `onSave()` is lighter still (Recipe 7). |
| **Infolist field *binding* declarations** | The *auto-binding* form (`TextEntry::make('title')` that resolves `$record->title` itself) does not exist and is not planned — by design. Read-only record detail is covered instead by the display-value family (`displayValue`/`displayImage`/`displayRichtext`/`displayKeyValue`, M-96): the author passes each value directly (Recipe 2). One narrow exception: inside a **modal**, `displayValue(...)->field('name')` binds by name to the modal's query result — but it resolves from modal data, not from a page record, and is incompatible with the server-baked kinds (date/datetime/number/money). |
| ~~CSV export~~ / **import** | **Export composes now:** `ExportAction::make($s)` in `headerActions()`/`bulkActions()` downloads CSV or XLSX (see [authoring-pages.md](./authoring-pages.md#export--exportaction--columnexport)). Import does not exist yet; it is planned together with queued runs. |
| **Global search over records** | Table-level `->searchable()` and per-column `->searchable()` work within a single table; there is no cross-model record search. Note the **⌘K command palette does exist** (`PanelConfig::commandPalette()`, `Command::make()`) — it searches nav items and author-declared commands, not table rows. Record-level global search remains an open gap. |
| **Multi-tenancy** | No tenant-scoping middleware or team-switching mechanism exists. Listed as backlog in `docs/backlog.md`. |
| **Saved filters / filter presets** | No persistence layer for user-saved filter states. Listed as backlog 🟡. |
| **Registration** | Sign-in, password reset, the profile page and email verification ship: `php artisan admin:install --auth` publishes them as subclasses of `Tbtop\Admin\Auth\*` (see [wiring.md](./wiring.md#auth-pages)). `--2fa` adds TOTP two-factor sign-in with recovery codes, on Fortify's columns. Registration does not ship; there is no Fortify. |
