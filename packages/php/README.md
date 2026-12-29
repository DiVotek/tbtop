# tbtop/admin

[![Latest Version on Packagist](https://img.shields.io/packagist/v/tbtop/admin.svg?style=flat-square)](https://packagist.org/packages/tbtop/admin)
[![Total Downloads](https://img.shields.io/packagist/dt/tbtop/admin.svg?style=flat-square)](https://packagist.org/packages/tbtop/admin)

> Part of [Tabletop](https://github.com/DiVotek/tbtop): one Laravel admin panel DSL in PHP,
> [Go](https://github.com/DiVotek/tbtop/tree/main/packages/go),
> [Rust](https://github.com/DiVotek/tbtop/tree/main/packages/rust) and
> [Node.js](https://github.com/DiVotek/tbtop/tree/main/packages/node), rendered by one React
> client. Website: [tbtop.dev](https://tbtop.dev) · Live demo: [demo.tbtop.dev](https://demo.tbtop.dev)

The PHP half of **Tabletop**, a Laravel admin builder. It is page-first: you
compose each admin page with a fluent PHP DSL (the `S` builder) and own its
queries, its forms and its save. There is no resource class to override; for
plain CRUD, `make:tbtop-resource` writes ordinary pages. Each page serializes
to a JSON structure and ships as Inertia props. The companion npm package
[`@tbtop/inertia-admin`](https://www.npmjs.com/package/@tbtop/inertia-admin)
is the React client that interprets that JSON and renders it — **no Livewire**.

Laravel owns everything backend: auth, validation, queues, migrations,
notifications. The DSL owns page composition. The client owns rendering. Both
packages release in lockstep from a single version, so install them together.

Full source, the reference demo app, and docs live at
[github.com/DiVotek/tbtop](https://github.com/DiVotek/tbtop).

## Requirements

| | |
|---|---|
| PHP | `^8.4` |
| Laravel | 12 or 13 (`illuminate/contracts ^12.0\|\|^13.0`) |
| Inertia | `inertiajs/inertia-laravel ^3.1` |
| React | `react` and `react-dom` `^19` (peer deps of the npm package) |
| Build | Vite with **Tailwind v4** — the client ships a Tailwind source, not built CSS |

Both packages release in lockstep and must carry the **same version**.

## Installation

```bash
composer require tbtop/admin
npm install @tbtop/inertia-admin
```

Publish the config file:

```bash
php artisan vendor:publish --tag="tbtop-admin-config"
```

The package ships migrations for the media-library tables. They are registered
with Artisan automatically, so `php artisan migrate` picks them up — **run it**;
nothing migrates on install. To customize them first, publish with
`--tag="tbtop-admin-migrations"` before migrating.

Then publish the host wiring:

```bash
php artisan admin:install
```

This writes three files into your app — `resources/views/admin.blade.php`
(the root view), `resources/js/admin.tsx` (the admin entry) and
`resources/css/admin.css`. Existing files are left untouched unless you pass
`--force`. The panel renders on its **own** Inertia entry rather than your
app's main one: the bundle is large (the richtext chunk alone is ~270KB) and a
public frontend shouldn't pay for it.

Four steps remain, in files the package deliberately does not patch, plus a fifth for some hosts:

1. Add the admin entry to the Vite input list in `vite.config.js` (or `.ts`), after the inputs
   you have (a fresh Laravel skeleton lists `resources/js/app.js`):

   ```js
   input: ['resources/css/app.css', 'resources/js/app.js', 'resources/js/admin.tsx'],
   ```

2. Point the panel at the published root view — `->rootView('admin')` in your
   `Panel::configure()`.

3. Make sure the host compiles **Tailwind v4** — the client ships a Tailwind
   source, not built CSS:

   ```bash
   npm install -D tailwindcss @tailwindcss/vite   # and add tailwindcss() to the Vite plugins
   ```

4. Install the client package and build:

   ```bash
   npm install @tbtop/inertia-admin && npm run build
   ```

5. Only if your `web` middleware group has no Inertia middleware (a Blade-only
   host, or no frontend at all): add it to the panel, and to the `middleware()`
   of every page that overrides it, the sign-in and password reset pages
   included. An override replaces the panel stack, and a page without the
   Inertia middleware shows no validation errors.

   ```php
   ->middleware(['web', \App\Http\Middleware\HandleInertiaRequests::class])
   ```

## Your first panel

A panel is one admin instance — its prefix, guard, pages and UI locales. Create
one class, point it at a directory, and every page under that directory is
discovered and routed:

```php
namespace App\Admin;

use Tbtop\Admin\Panels\Panel;
use Tbtop\Admin\Panels\PanelConfig;

class AdminPanel extends Panel
{
    public function configure(PanelConfig $panel): PanelConfig
    {
        return $panel
            ->id('admin')                  // route-name namespace: tbtop.admin.*
            ->prefix('admin')              // routes live under /admin
            ->rootView('admin')            // the view admin:install published
            ->discoverPages(
                in: app_path('Admin/Pages'),
                for: 'App\\Admin\\Pages',
            );
    }
}
```

Register the **panel** (not each page) in `config/tbtop-admin.php`:

```php
'panels' => [\App\Admin\AdminPanel::class],
```

The guard defaults to `web` and `auth:{guard}` is applied on top of the panel's
middleware. The login screen itself is not shipped ready-made: `php artisan admin:install
--auth` publishes sign-in and password reset pages and prints the guest-redirect step;
`--2fa` adds a two-factor challenge (see `docs/ai/wiring.md`, "Auth pages"). `->guard()`,
`->middleware()`, `->navigation()` and `->locales()` override the defaults.

Scaffold a page with `php artisan make:tbtop-page Brands` — it lands in the
discovery root and needs no registration. For a model's list, create and edit
pages, `php artisan make:tbtop-resource Brand` writes them from its table. Pages that live outside that root, or
one that must be the panel's first route, are listed explicitly with
`->pages([...])`; discovery merges them and drops duplicates.

Discovery is cached for production: run `php artisan tbtop:cache-pages` on
deploy, and `php artisan tbtop:clear-cached-pages` after adding a page while the
cache is warm.

## A page, in PHP

```php
class BrandsIndexPage extends Page
{
    public static function path(): string
    {
        return 'brands';
    }

    public static function nav(): ?array
    {
        return ['group' => 'Content', 'label' => 'Brands', 'order' => 2, 'icon' => 'star'];
    }

    public function view(S $s): Node
    {
        return $s->stack([
            $s->table('brands')
                ->columns([
                    Column::make('name')->label('Name')->kind('text')->translatable()->searchable(),
                    Column::make('slug')->label('Slug')->kind('text'),
                    Column::make('website')->label('Website')->kind('text'),
                ])
                ->defaultSort('id', 'asc')
                ->paginate(25, [10, 25, 50])
                ->query(fn () => Brand::query())
                ->toNode(),
        ]);
    }
}
```

Drop the class under the panel's discovery root and its route, nav entry, and
table/data endpoints are wired automatically. See
[`apps/demo/app/Admin/Pages`](https://github.com/DiVotek/tbtop/tree/main/apps/demo/app/Admin/Pages)
in the monorepo for larger, real examples (forms, actions, filters, uploads).

## Architecture boundary

- **PHP DSL** (this package) composes pages: tables, forms, fields, actions,
  layout — and serializes them to StructureNode JSON.
- **Laravel** owns the backend: validation rules, queues, migrations, auth,
  notifications. The DSL never reinvents these — it wires into them.
- **React client** (`@tbtop/inertia-admin`) owns rendering: it interprets the
  JSON and renders the 26 field kinds, tables, forms, and layout blocks.

A JSON Schema (`packages/contracts/structure.schema.json` in the monorepo) is
the wire contract both sides are tested against, so the DSL and the client
never silently drift apart.

## Testing

```bash
composer test
```

## Contributing

Please see [CONTRIBUTING.md](https://github.com/DiVotek/tbtop/blob/main/CONTRIBUTING.md)
in the monorepo.

## Security Vulnerabilities

Please see [SECURITY.md](https://github.com/DiVotek/tbtop/blob/main/SECURITY.md)
for how to report a vulnerability.

## Credits

- [Divotek](https://github.com/DiVotek)

## License

The MIT License (MIT). Please see [License File](LICENSE.md) for more information.
