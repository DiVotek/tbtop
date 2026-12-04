# Upgrade guide

What to change in a host when moving to a new minor (a new major from 1.0).
Patches never need a step here. The rules behind it: [VERSIONING.md](VERSIONING.md).

Before upgrading, read the host's `deprecations` log channel: every deprecated
call it lists is a candidate for removal in the next minor.

Each breaking change gets a `###` entry under its release's heading, in the PR
that makes the change. The release tooling refuses a breaking release whose
heading has none.

## 0.9 → 0.10

### Static options validate the submitted value

`options()` on a Select, Radio, CheckboxList or ToggleButtons, and on an inline
`selectColumn()`, used to be display-only: the server accepted any value unless the field
declared its own rule. The option list now adds an `in` rule over its values when the rules
are collected, in PHP and in Node. A value outside the list answers 422; an empty value still
passes unless a rule demands one (`nullable` joins the rules otherwise), and a disabled option
is still accepted. A list value (CheckboxList, `multiple()`) also gets `array`, with the `in`
on each element under `key.*`.

A Select with `query()` or `creatable()` is unchanged, and so is a field that declares its
own `in:` rule. If a field must accept values it does not list (a legacy value on old
records, options narrowed per user), add `->allowAnyValue()`. The rule checks the whole
submitted form, so a record still holding a value its field no longer lists fails every save
of that form, not only edits of that field: find such values before upgrading, then fix the
records or mark the field `allowAnyValue()`.

## 0.8 → 0.9

### `@inertiajs/react` is a peer dependency of `@tbtop/inertia-admin`

The client package used to list `@inertiajs/react` as its own dependency. It is now a peer
dependency (`^3.3.1`), like `react` and `react-dom`: the host installs Inertia, and the admin
uses the host's copy. One copy means one router, so a host can no longer end up with the
admin's links calling a second, uninitialised Inertia router.

An Inertia React host already lists `@inertiajs/react` in its own `package.json` and needs no
change. npm 7+, pnpm 8+ and bun install missing peers on their own. Yarn does not (it only
warns), nor do older npm and pnpm: add it yourself there, or to make the version explicit:

```bash
npm install @inertiajs/react   # or: yarn add @inertiajs/react
```

Keep `@inertiajs/react` in the Vite `resolve.dedupe` list if it is there already.

## 0.7 → 0.8

0.8.1 is the first release under this policy (0.8.0 is skipped, see
[VERSIONING.md](VERSIONING.md#skipped-versions)).

### Duplicate page slugs fail at boot on every panel

A panel with an explicit `pages()` list now rejects duplicate slugs and paths, as
`discoverPages()` panels already did. Two pages with the same class basename, say
`ReceiptPage` from two packages, used to share route names: `route()` silently went to the
first page and `route:cache` threw a `LogicException`. Override `slug()` on one of them:

```php
public static function slug(): string
{
    return 'inventory-'.parent::slug();
}
```

The slug is part of the page's route names and endpoint URLs, so update any hard-coded
`route('tbtop.{panel}.{slug}')` calls for the renamed page.

### Laravel 11 is no longer supported

`tbtop/admin` now requires `illuminate/contracts ^12.0||^13.0`. Upgrade the host to
Laravel 12 or 13 before `composer update tbtop/admin`. Composer refuses the update on
Laravel 11. PHP stays `^8.4`.

### `displayHtml()` is sanitized by default

`$s->displayHtml($html)` now runs the HTML through `symfony/html-sanitizer` (W3C safe
baseline) on the server. Dropped: `<script>`, `<iframe>`, `<style>`, inline SVG, event
handlers (`on*`), `class`, `style` and `data-*` attributes, `javascript:` URLs. Kept: ordinary
text markup, tables, images, links with http(s)/mailto/tel or relative URLs,
`target`/`rel` on links. Images only from http(s) or relative URLs (no `data:`). Input over 1 MB is truncated before sanitizing.

If a page renders author-owned markup that relies on dropped parts (inline SVG icons,
`class`/`style` styling, embeds), opt out on that block:

```php
$s->displayHtml($html)->trusted();
```

Only call `trusted()` on markup the author controls. Never on record data.

`markdown()` is unchanged (it already stripped embedded HTML unless `->allowHtml()`).

### `meta.disabled` is always a boolean

`disabled()` now exists on every builder that carries meta and accepts a Closure
(`->disabled(fn () => ! $user->isAdmin())`). The value on the wire is cast to a
boolean, so `meta('disabled', 0)` now serializes as `false` and `meta('disabled', 'yes')`
as `true`. A client block that read a non-boolean `meta.disabled` gets a boolean instead.
Nothing changes for `disabled()` / `disabled(false)` or `meta('disabled', true)`.

### MCP `search` returns a short index; form values are opt-in

A bare `search()` call now returns an index (pages, executable ids with kind and label,
table names) instead of every form. `search` with a `page` lists the forms but sends their
current `values` only when the call passes `values: true`. An MCP client that read form
values from the bare search must call `search({ page, values: true })` instead.
Nothing changes for a host's PHP code.
