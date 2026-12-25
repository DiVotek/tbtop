---
name: tbtop-admin
description: Where each part of the tbtop/admin PHP DSL lives in the installed package (vendor/tbtop/admin). Use when writing or changing admin pages, forms, fields, tables, actions, the panel shell, MCP access or tbtop() page tests.
---

# tbtop/admin for PHP

The installed package is the reference, at the version this app uses. Paths
below are relative to `vendor/tbtop/admin/`.

- `docs/ai/api/*.md`: every public method with its docblock, generated from the source.
- `docs/ai/*.md`: how parts compose, and their gotchas.
- `packages/php/src/`: the source.

Search before building: `grep -ril <name> vendor/tbtop/admin/docs/ai/`. Most
"missing" features exist.

## Model

A page is a class extending `Tbtop\Admin\Pages\Page` with a static `path()`. Its
`view(S $s)` runs per request and returns a tree built with the `S` builder.
Endpoints rebuild the page and find closures by name, so names stay stable and
unique within a page. Validation is Laravel rules, always on the server. The
backend (auth, queues, models) is plain Laravel. Read `docs/ai/README.md`
("where does my code go") first.

## Tables

Listing records: columns, search, filters, tabs, groups, summaries, inline edit,
drag reorder, polling, export, soft deletes.

- `docs/ai/api/tables.md`: `TableBuilder`, `Column`, `Tab`.
- `docs/ai/authoring-pages.md`: tables section; `docs/ai/recipes.md` for compositions.
- `packages/php/src/Dsl/TableBuilder.php`, `Column.php`, `Tab.php`, `Summary.php`.
- `packages/php/src/Dsl/Actions/`: export, delete, restore, force delete.

## Forms and fields

Forms, every field kind, validation, fields that depend on or show for others.

- `docs/ai/api/fields.md`: methods every field has, then each kind with its concerns.
- `docs/ai/fields.md`: select progression, uploads, translatable and dependent fields.
- `packages/php/src/Dsl/Fields/`: one class per field kind; `Dsl/Concerns/` for shared options.
- `packages/php/src/Dsl/FormBuilder.php`, `Cond.php`: forms and the conditions for `hiddenIf`, `disabledIf`, `requiredIf`.

Only `requiredIf` adds a server rule. A hidden field still arrives: validate it as if visible.

## Actions and effects

Buttons on pages, rows, selections and sections; modals and confirmations; what a
handler sends back.

- `docs/ai/api/actions.md`: `ActionBuilder`, `Effects`, `FormBuilder`.
- `docs/ai/authoring-pages.md`: the closed effect set and the handler context.
- `packages/php/src/Dsl/ActionBuilder.php`, `packages/php/src/Actions/Effects.php`, `ActionCtx.php`.

A new client behaviour is a custom client handler or a redirect, never a new effect.

## Layout and display

- `docs/ai/api/builder.md`: every `S` factory (sections, grid, tabs, flex, menus).
- `docs/ai/api/blocks.md`: display blocks, stats, charts, lists, live regions.
- `docs/ai/authoring-pages.md`: layout option vocabulary.
- `packages/php/src/Dsl/S.php`.

## Panel shell and look

- `docs/ai/api/panel.md`: `PanelConfig`, `Chrome`, navigation, command palette.
- `packages/php/src/Panels/`, `Navigation/`, `CommandPalette/`.

## Extending, media, auth, MCP

- `docs/ai/wiring.md`: endpoints, transport rule, custom field kinds and client components.
- `packages/php/src/Media/`, `Pages/MediaLibraryPage.php`: media library.
- `docs/ai/api/notifications.md`, `packages/php/src/Notifications/`: the bell.
- `packages/php/src/Auth/`: sign-in, reset, verify, profile, two-factor (`php artisan admin:install --auth`).
- `packages/php/src/Mcp/`: the MCP server.
- `php artisan make:tbtop-resource Post`: CRUD pages from a model.

## Testing

`docs/ai/testing.md` and `docs/ai/api/testing.md`: `tbtop(Page::class)` drives
forms, modals, actions and tables through the real endpoints.

This skill ships with the package. `php artisan boost:install` or `php artisan tbtop:skills` installs it; rerun after an upgrade and edit the app's own skills, never this copy.
