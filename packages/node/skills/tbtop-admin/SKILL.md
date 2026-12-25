---
name: tbtop-admin
description: Where each part of the @tbtop/admin TypeScript DSL lives in the installed package (node_modules/@tbtop/admin). Use when writing or changing admin pages, forms, fields, tables, actions, the panel shell, MCP access or testAdmin() page tests.
---

# @tbtop/admin for Bun and Node

The installed package is the reference, at the version this app uses. Paths
below are relative to `node_modules/@tbtop/admin/`.

- `src/`: the source; every public method carries its doc comment.
- `docs/*.md`: the host guide (panel config, data, media, MCP, testing) and `docs/differences.md`, what differs from PHP.
- `dist/*.d.ts`: the same types, built.

Search before building: `grep -rn "<name>(" node_modules/@tbtop/admin/src/`.
Most "missing" features exist.

## Model

A page is `definePage({ path, title, nav, view })` (`src/server/page.ts`); `view(s)`
runs per request and returns a tree built with `s`. Paths are relative to the
panel prefix and take `$param` segments. Endpoints rebuild the page and find
closures by name, so names stay stable and unique within a page. The panel is
`createAdmin({...})` (`src/server/admin.ts`, `src/server/config.ts`). Data goes
through a `QueryDriver` (`@tbtop/admin/kysely`, `/memory`), not an ORM; validation
is Laravel's rule strings, checked on the server. Read `docs/getting-started.md` first.

## Tables

Listing records: columns, search, filters, tabs, groups, summaries, inline edit,
drag reorder, polling, export, soft deletes.

- `src/dsl/table/table.ts`: the table builder; `column.ts`, `tab.ts`, `summary.ts`, `search.ts`.
- `src/dsl/actions/`: export, delete, restore, force delete (`softDeletes.ts`).
- `docs/porting.md`: typed tables and queries.

## Forms and fields

Forms, every field kind, validation, fields that depend on or show for others.

- `src/dsl/fields/`: `field.ts` holds what every field has; one file per family (`strings.ts`, `choices.ts`, `files.ts`, `nested.ts`, `richtext.ts`, ...).
- `src/dsl/form.ts`, `src/dsl/cond.ts`: forms and the conditions for `hiddenIf`, `disabledIf`, `requiredIf`.
- `src/dsl/rules.ts`, `docs/data.md` (validation): the rules and host rules (`unique`, `exists`).

Only `requiredIf` adds a server rule. A hidden field still arrives: validate it as if visible.

## Actions and effects

Buttons on pages, rows, selections and sections; modals and confirmations; what a
handler sends back.

- `src/dsl/action.ts`, `src/dsl/actionCtx.ts`: actions and the handler context.
- `src/dsl/effects.ts`: the closed effect set.

A new client behaviour is a custom client handler or a redirect, never a new effect.

## Layout and display

- `src/dsl/s.ts`: every `s` factory (sections, grid, tabs, flex, menus, display blocks).
- `src/dsl/layout.ts`, `blocks.ts`, `stat.ts`, `chart.ts`, `list.ts`, `liveRegion.ts`.

## Panel shell and look

- `docs/panel.md`: navigation, chrome, palette, appearance, locales, several panels.
- `src/server/chrome/`: `chrome.ts`, `appearance.ts`, `environment.ts`, `navigation.ts`, `palette.ts`.

## Extending, media, auth, MCP

- `src/dsl/registry.ts`: custom field kinds (pair with `defineFieldClient` in `@tbtop/inertia-admin`).
- `docs/media.md`, `src/server/media/`: media library (`createAdmin({ media })`).
- `src/notifications/`: the bell.
- `src/auth/`, `docs/getting-started.md` (sign in): login, reset, verify, profile, two-factor (`createAdmin({ auth })`).
- `docs/mcp.md`, `src/server/mcp/`: the MCP server and codemode (`@tbtop/admin/quickjs`).

## Testing

`docs/testing.md` and `src/testing/`: `testAdmin()` from `@tbtop/admin/testing`
drives pages, forms, modals, actions and tables through the real endpoints.

This skill ships with the package. `npx tbtop-admin skills` installs it; rerun after an upgrade and edit the app's own skills, never this copy.
