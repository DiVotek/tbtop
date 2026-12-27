# Upgrade guide

What to change in a host when moving to a new minor (a new major from 1.0).
Patches never need a step here. The rules behind it: [VERSIONING.md](VERSIONING.md).

Before upgrading, read the host's `deprecations` log channel: every deprecated
call it lists is a candidate for removal in the next minor.

Each breaking change gets a `###` entry under its release's heading, in the PR
that makes the change. The release tooling refuses a breaking release whose
heading has none.

## 0.10 → 1.0

### Go: laravel-go v0.7.0 and Rust: laravel-rust 0.7 are required

`packages/go` now requires `go.laravel.com` v0.7.0 (was v0.5.0) and `tbtop-admin` requires
`laravel-rust` 0.7 (was 0.5). Upgrade the framework first, following the v0.6 and v0.7 sections
of its own guide (`docs/upgrade.md` in the module or the crate): new English plural rules can
change a model's default table name (`Medium` reads `media`), Go's `Middleware.Proxies` is
`TrustedProxies`, and `numeric.Decimal` no longer compares with `==`. Then the panel; it needs
no code change of its own.

Both frameworks now cap a sign-in at five attempts a minute per login and client network inside
`auth.Validate` / `Auth::validate`. The panel's own limit can therefore only lower that number:
`adminauth.Auth.MaxLoginAttempts` (Go) and `LoginPage::max_attempts` (Rust) above 5 now count
as 5. The panel's key also moved from the client's IP to its network (an IPv6 `/64`), as the
frameworks count it.

## 0.9 → 0.10

0.10.1 is the first 0.10 release (0.10.0 is skipped, see
[VERSIONING.md](VERSIONING.md#skipped-versions)). It is the last breaking release before 1.0.

### Duplicate form, action, table, chart and stat names fail the page build

Endpoints resolve these by name alone, so a second registration under a name used to
replace the first one silently (the last one won in PHP and Node). Two tables that each
carry `DeleteAction::make($s, …)` both got the name `delete`, and both Delete buttons ran
one handler with the other table's row ids. Now the page throws a `LogicException` (PHP) or
an `Error` (Node) while it is built, naming the kind and the name:

```
Duplicate action name "delete" on one page: endpoints resolve actions by name, …
```

Give each a distinct name, for example `DeleteAction::make($s, $using, name: 'delete-page')`
(`DeleteAction.make(s, using, { name: "delete-page" })` in Node). Two exceptions keep working:
an action no endpoint answers (no `handle()`, no `query()`: a `url()`, a `submit()`, an
`ExportAction`) may repeat, so one Save/Cancel footer can sit in two forms and a header and a
bulk `ExportAction` can both keep the name `export`; and a `when(false)` entry neither clashes
with an included one nor hides it.

### Go: laravel-go v0.5.0 and Rust: laravel-rust 0.5 are required

`packages/go` now requires `go.laravel.com` v0.5.0 (was v0.3.0) and `tbtop-admin` requires
`laravel-rust` 0.5 (was 0.4): both bring the frameworks' translations, which the panel now uses.
Upgrade the framework first, following its own guide (`docs/upgrade.md` in the module or the
crate; for Go from v0.3 that is the v0.4 and the v0.5 sections, such as `Mailable.Build` and
`Notification.Messages` taking a `context.Context`), then the panel.

Every panel request now runs in the panel's UI locale, so the framework's own text follows it:
the reset and verification mails, framework validation, and `lang.Get` / `lang::get!` in your
pages. Panel labels, titles, option labels and validation messages are translated through the
app's `lang/*.json` (text without a translation is shown as written); `laravel lang:publish uk`
writes Laravel's validation templates for you to translate; the Go module already ships them in
Ukrainian.

### Go: `Panel.Strings`, `Panel.Messages` and `Panel.ValidationMessages` are removed

The panel reads every text from the app's lang files, as any Laravel for Go package does. Move
each dictionary into `lang/<locale>.json` (create the file with `laravel lang:publish <locale>`):

- `Panel.Strings["en"]["blocks.hero"] = "Hero"` becomes `"blocks.hero": "Hero"` in
  `lang/en.json`. A locale without the key falls back to `APP_FALLBACK_LOCALE`, not to
  `Panel.Locale`'s dictionary.
- `Panel.Messages["uk"]["action.save"] = "…"` becomes `"tbtop-admin::action.save": "…"`: the panel's own
  keys sit under the `tbtop-admin::` prefix there, so they can't collide with the app's keys. A key
  outside the package's catalog no longer reaches the client's `tbtop.messages`.
- `Panel.ValidationMessages["uk"]["required"] = "…"` becomes a translation of Laravel's English
  template, `"The :attribute field is required.": "…"`. `ValidateOptions.Messages` still overrides
  one form's messages by rule.

`Ctx.Messages`, `Ctx.Strings`, `Ctx.ValidationMessages` and `Panel.StringsFor` are gone with them.

### Deprecated link and pagination aliases are removed

Each of these raised an `E_USER_DEPRECATED` since 0.7 or 0.8; read the host's `deprecations`
log channel to find the calls. The replacements behave the same.

| Removed | Write instead |
| --- | --- |
| `TableBuilder::perPage($n)` | `->paginate($n)` (pass the per-page options as the second argument) |
| `ActionBuilder::visit($href)` | `->url($href)` |
| `ActionBuilder::visit($href, newTab: true)` | `->url($href)->openUrlInNewTab()` |
| `NavItem::newTab()` | `->openUrlInNewTab()` |
| `Command::openInNewTab()` | `->openUrlInNewTab()` |
| `NotificationAction::openInNewTab()` | `->openUrlInNewTab()` |
| `Stat::openInNewTab()` | `->openUrlInNewTab()` |

The testing API's `->perPage()` on a table tester is not affected.

### `section()` no longer takes `'action'`

The `'action' => ['label' => …, 'url' => …]` option now throws `InvalidArgumentException`,
also when its value is `null`. Use a header action:

```php
$s->section(['title' => 'Pages', 'actions' => [
    $s->action('open-pages')->label('Open pages')->url('/admin/pages')->link()->size('sm'),
]], [...]);
```

On the client, a hand-built section payload's `options.action` is no longer rendered, and
the `action` key is gone from the `s.section()` builder type.

### `badge()` no longer takes a bare color

A badge map entry must be a descriptor array. `['paid' => Color::Success]` or
`['paid' => 'success']` now throws `InvalidArgumentException`:

```php
Column::make('status')->badge(['paid' => ['color' => Color::Success]]);
```

### `registerTableIcon` is removed from `@tbtop/inertia-admin`

Import `registerIcon` instead; it takes the same arguments.

### Go: MCP `describe("<namespace>")` lists operations without their types

The codemode `run` tool's `describe("<namespace>")` now lists a namespace's operations by name
and summary only. A script that relied on it for argument and answer types reads
`describe("<operation>")`, or several at once with `describe(["<op>", "<op>"])`, before calling
them. The registry is experimental; only Go has it.

### Go: rebuild WebP variants once

Variants made from a lossy WebP original came out washed out (white as light grey, black as dark
grey) before 0.10.1. Rebuild them once after upgrading, from a command or a one-off job:

```go
res, err := panel.RegenerateMedia(ctx, nil, true) // nil = every profile, true = rebuild existing
if err != nil {
	return err
}
log.Printf("rebuilt %d media, %d variants, %d failed", res.Media, res.Variants, len(res.Failed))
```

Only a Go site with a media library and WebP uploads needs this; PHP and Node were not affected.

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
