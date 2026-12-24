---
name: tbtop-admin-go
description: Where each part of the tbtop admin Go DSL (github.com/DiVotek/tbtop/packages/go/admin) lives in the installed module. Use when writing or changing admin pages, forms, fields, tables, actions, the panel shell, a panel Package, MCP access or admintest tests.
---

# tbtop admin for Go

The installed module is the reference: its doc comments name every option and
its gotchas. This skill says which file to open for what.

```sh
DIR=$(.agents/skills/tbtop-admin-go/scripts/source-path.sh)   # module source, this app's version
go doc github.com/DiVotek/tbtop/packages/go/admin TableBuilder # one type with its methods
```

Paths below are relative to `$DIR`. Usage of almost every builder is in
`admin/kitchensink_test.go` and `admin/example_test.go`.

## Model

A **Panel** is one admin area; a **Page** has a `View(s, page)` that runs on
every request with a fresh **S**, the builder. Endpoints rebuild the page and
find closures by name, so names stay stable and unique within a page. A DSL
misuse panics while the page is built; `admintest.CheckPages` catches it in
`go test`.

## Tables

Listing records: columns, search, filters, tabs, groups, summaries, inline
edit, drag reorder, polling, export, soft deletes.

- `admin/table.go`: `TableBuilder`, tabs, filters, groups, pagination, reorder.
- `admin/table_model.go`: `S.TableFor[T]` and `Scope` (narrows rows, counts, tabs, export and actions at once).
- `admin/column.go`: `Col` and every column option and kind; summaries.
- `admin/actions_prebuilt.go`: export, delete, `SoftDeletes`.

## Forms and fields

Forms, every field kind, validation, fields that depend on or show for others.

- `admin/form_typed.go`: `S.FormFor[Input]` with `OnSubmit`; `admin/form.go` for map data.
- `admin/field.go`: options and rules every field has, `RequiredIf`/`HiddenIf`, `DependsOn`.
- `admin/fields_text.go`, `admin/fields_choice.go`, `admin/fields_nested.go`: the field kinds (text, number, password, select, dates, repeater, relation, upload, media, richtext).
- `admin/cond.go`: conditions for `HiddenIf`, `DisabledIf`, `RequiredIf`.
- `admin/options_source.go`: options loaded or searched on the server.
- `admin/validation*.go`, `admin/rule_messages.go`: rules and messages; `unique`/`exists` need `Panel.HostRules`.

Only `RequiredIf` adds a server rule. A hidden field still arrives: validate it as if visible.

## Actions and effects

Buttons on pages, rows, selections and sections; modals and confirmations; what
a handler sends back.

- `admin/action.go`: `ActionBuilder` and `Effects`, the closed set of client effects.
- `admin/actions_typed.go`: `S.RowAction[T]`, `S.BulkAction[T]`.
- `admin/actions_prebuilt.go`: create, edit, view, delete, replicate, save, export, restore.

A new client behaviour is a custom handler (`ActionBuilder.Custom`) or a redirect, never a new effect.

## Layout and display

- `admin/layout.go`: sections, grid, rows, tabs, aside, action groups, menus.
- `admin/blocks.go`: read-only text, HTML, markdown, alerts, images, values.
- `admin/widgets.go`: stats, charts, lists, live regions.

## Panel shell and look

- `admin/panel.go`: `Panel` (brand, navigation, locales, gates, ⌘K palette, environment badge, `Appearance`, `Chrome` for your own header, sidebar and footer) and `Page`.
- `admin/client.go`: the client bundle and client plugins for custom field components.

## Changing a page you did not write

`admin/modify.go`, `admin/modify_view.go`, `admin/modify_data.go`:
`panel.Modify(name, ...)` with `Page.EditView` finds nodes by key and inserts,
replaces, wraps or removes them, and saves the host's own fields beside a form.

## Extending, media, auth, MCP

- `admin/extend.go`, `admin/package.go`: `Package` adds a library's pages; `SkillsPackage` ships skills.
- `admin/s.go`, `InitField` in `admin/field.go`: a custom field kind.
- `admin/media.go` and `admin/media_*.go`: media library and picker.
- `admin/notifications.go`: the bell.
- `admin/adminauth/`: sign-in, reset, verify, profile, two-factor pages.
- `admin/mcp/`: the MCP server, codemode `run`, extra operations.
- `admin/make_resource.go`: `go run . make:tbtop-resource Post` writes CRUD pages from a table.

## Testing

`admin/admintest/`: visit pages, fill and submit forms, run actions and read
tables through the real endpoints. Every panel gets one
`admintest.New(...).CheckPages(panel, params)` test.

This skill is written by `skills:install`. Rerun it after an upgrade; edit the app's own skills, never this copy.
