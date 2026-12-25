---
name: tbtop-admin
description: Where each part of the tbtop-admin Rust DSL lives in the crate source this app builds against. Use when writing or changing admin pages, forms, fields, tables, actions, the panel shell or MCP access.
---

# tbtop-admin for Laravel for Rust

The crate source is the reference, at the version this app uses (__VERSION__).
Paths below are relative to it: `ls -d ~/.cargo/registry/src/*/tbtop-admin-__VERSION__`
(for a path or git dependency, `cargo metadata --format-version 1` names it).
Every public item carries its doc comment; `cargo doc -p tbtop-admin --open`
renders them, and https://docs.rs/tbtop-admin/__VERSION__ has the same.

Search before building: `grep -rn "pub fn <name>" src/`. Most "missing"
features exist. `README.md` is the host guide.

## Model

A page implements `Page` (`src/server/panel/mod.rs`); its view runs per request
and returns a tree built with `S` (`src/dsl/s.rs`). Endpoints rebuild the page
and find callbacks by name, so names stay stable and unique within a page. The
panel is `PanelConfig` (`src/server/panel/config.rs`), served by
`TabletopServiceProvider` (`src/provider.rs`). Data goes through a driver
(`src/server/driver.rs`, `SqlDriver` with the `database` feature). Validation is
Laravel's rule strings (`src/validation/`), always on the server. Start from
`use tbtop_admin::prelude::*;` (`src/lib.rs`).

## Tables

Listing records: columns, search, filters, tabs, groups, summaries, inline edit,
drag reorder, polling, export.

- `src/dsl/table/mod.rs`: the table builder; `column.rs`, `tab.rs`, `summary.rs`, `related.rs`.
- `src/server/tables/`: how a table request is answered (params, bulk, export).

## Forms and fields

Forms, every field kind, validation, fields that depend on or show for others.

- `src/dsl/fields/mod.rs`: what every field has; `kinds.rs` one builder per kind; `options.rs`, `query.rs` for choices.
- `src/dsl/form.rs`, `src/dsl/cond.rs`: forms and the conditions for `hidden_if`, `disabled_if`, `required_if`.
- `src/validation/`: rules, messages and `HostRules` (`unique`, `exists`).

Only `required_if` adds a server rule. A hidden field still arrives: validate it as if visible.

## Actions and effects

Buttons on pages, rows, selections and sections; modals and confirmations; what a
handler sends back.

- `src/dsl/action.rs`, `src/dsl/callback.rs`: actions and the handler context.
- `src/dsl/effects.rs`: the closed effect set.

A new client behaviour is a custom client handler or a redirect, never a new effect.

## Layout and display

- `src/dsl/s.rs`: every `S` factory (sections, grid, tabs, flex, menus, display blocks, stats, charts).
- `src/dsl/layout.rs`, `blocks.rs`, `widgets.rs`.

## Panel shell and look

- `src/server/panel/config.rs`: brand, chrome, user menu, layout, theme, density, environment badge, locales.
- `src/server/chrome.rs`: the props every page shares (navigation, chrome trees).

## Extending, media, auth, MCP

- `S::register_field`, `custom_field`, `custom_block` in `src/dsl/s.rs`: app-specific kinds (pair with `defineFieldClient` in `@tbtop/inertia-admin`).
- `src/server/media/`: media library (`SqlMediaLibrary`), `tbtop:media-regenerate`.
- `src/server/notifications.rs`: the bell.
- `src/auth.rs`: sign-in, reset, verify, profile, two-factor pages.
- `src/server/mcp/`: the MCP server and codemode.
- `cargo run -- make:tbtop-resource Post` (`database` feature): CRUD pages from a table.

This skill ships with the crate. `cargo run -- tbtop:skills` installs it; rerun after an upgrade and edit the app's own skills, never this copy.
