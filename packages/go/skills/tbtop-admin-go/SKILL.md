---
name: tbtop-admin-go
description: Map of what the tbtop admin Go DSL (github.com/DiVotek/tbtop/packages/go/admin) can do and where each feature lives in the installed module. Use when writing or changing admin pages, forms, fields, tables, actions, widgets, panel settings, a panel Package, MCP access or admintest tests.
---

# tbtop admin for Go: capability map

This map says what the DSL can do and where it lives in the installed module.
The doc comment at that place is the reference for the version this app builds
with, so go straight to it:

```sh
DIR=$(.agents/skills/tbtop-admin-go/scripts/source-path.sh)   # the installed module
go doc github.com/DiVotek/tbtop/packages/go/admin TableBuilder.Groups
```

Paths below are relative to `$DIR`; dotted names (`TableBuilder.Groups`) are for `go doc`.
`example_test.go` and `kitchensink_test.go` hold runnable usage of most builders.
A feature is real when it is in `go doc` for the installed version.

## Model

- **Panel** (`admin/panel.go`): one admin area under a prefix. The host owns auth; the panel reads `Panel.User`, `Gates` decide who enters.
- **Page** (`admin/panel.go`): a path with `View(s, page)`. View runs on every request with a fresh `S`; endpoints rebuild the page and find closures by **name**, so names stay stable and unique within a page.
- **S** (`admin/s.go`): the builder for every node. Options chain.
- **Outcome** (`admin/action.go`): what a handler returns: `*Effects` (closed set), `Redirect`, or nil.
- **Misuse panics while the page is built.** `admintest.CheckPages` builds every page, so it fails in `go test`.

## Panel and shell (`admin/panel.go`)

| Can | Where |
| --- | --- |
| Brand, logos (dark variant), favicon | `Panel.Brand`, `BrandLogo`, `DarkModeBrandLogo`, `Favicon` |
| Navigation groups, extra items, user-menu items, breadcrumbs off | `Panel.NavigationGroups`, `NavigationItems`, `UserMenuItems`, `DisableBreadcrumbs`; per page `Page.Nav`, `Breadcrumbs` |
| ⌘K command palette with own commands | `Panel.CommandPalette` (`Palette`, `PaletteCommand`) |
| Environment badge ("staging") | `Panel.Environment`, `EnvironmentIndicator` (`EnvironmentBadge`) |
| Dark mode, default theme, density, content width, style preset | `Panel.Appearance` |
| Your own header, sidebar or footer nodes | `Panel.Chrome` |
| Abilities checked in views and actions | `Panel.Abilities`, `Panel.Can` |
| UI locales, content locales per record | `Panel.Locales`, `ContentLocales`, `ContentLocalesFor`, `OnLocaleChange` |
| Guest pages, public pages | `Panel.AllowGuests`, `Page.Public` |
| Hide a page from MCP | `Page.HideFromMCP` |
| Page title or subtitle from the record | `Page.TitleFn`, `SubtitleFn`, `Page.HeaderActions` |
| Unsaved-changes guard off | `Panel.DisableUnsavedGuard`; per form `FormBuilder.GuardUnsaved` |
| Upload storage defaults | `Panel.Uploads` (`admin/uploads_config.go`) |

## Forms and validation

| Can | Where |
| --- | --- |
| Typed form: fields checked against a struct's JSON names, handler gets the struct | `S.FormFor`, `FormBuilder.OnSubmit`, `FormBuilder.Record` (`admin/form_typed.go`) |
| Untyped form with a map | `S.Form` (`admin/form.go`) |
| Laravel rule strings, plus typed helpers | `FieldBase.Rules`; `StringRules`, `NumericRules`, `DatabaseRules` (`admin/field.go`) |
| `unique` / `exists` | need `Panel.HostRules`: `DatabaseHostRules()` (`admin/hostrules_db.go`) |
| Rules for one content locale | `FieldBase.RulesForLocale`, `Translatable` |
| `in` from static options, added on its own | `FieldBase.In`, opt out with `AllowAnyValue` |
| Cross-field rules | `Same`, `Different`, `Confirmed`, `RequiredWith`, `RequiredWithout` |
| Validate and read input outside a form | `Validate` (`admin/validation.go`, `admin/validation_struct.go`) |
| Custom messages | `admin/rule_messages.go` |

## Showing, hiding and dependent fields

| Can | Where |
| --- | --- |
| Hide, disable or require by other fields | `FieldBase.HiddenIf`, `DisabledIf`, `RequiredIf` with `If(...)` / `Cond*` (`admin/cond.go`) |
| A condition only the server knows | `CondServer`, `FieldBase.When`, `DisabledUsing` |
| Options that depend on another field, reset rules | `Dependencies.DependsOn`, `KeepValueOnParentChange`, `WhenParentEmpty` (`admin/field.go`) |
| A part of the page re-rendered when fields change | `S.LiveRegion`, `LiveRegion.DependsOn`, `Render` (`admin/widgets.go`) |

Only `RequiredIf` adds a server rule, and only for `=`, `!=`, `in`, `not in`,
`empty`, `not empty`, `truthy`. A hidden field still arrives: validate it as if visible.

## Fields

| Kind | Builders and non-obvious options |
| --- | --- |
| Text (`admin/fields_text.go`) | `Text` (`Mask`), `Textarea`, `Slug` (`FromField`), `Otp`, `Number` (`Step`, `Signed`, decimal comma), `Slider`, `Password` (`Secret`: keeps the stored value, `Clearable`, `Preview`), `Boolean`, `Checkbox`, `Colorpicker`, `Keyvalue`, `Tags` |
| Choice and dates (`admin/fields_choice.go`) | `Select` (`Searchable`, `Creatable` with a create form, `Multiple`), `Radio` (`Ternary`, `Boolean`), `CheckboxList`, `ToggleButtons`, `InFilter`; `Date` (`YearPicker`, `MinDate`), `Datetime` (UTC to app timezone), `Time` (`MinuteStep`, `Seconds`), `Daterange` (`DisabledRanges`, `RangesWith`) |
| Options from a source (`admin/options_source.go`) | `SelectField.From`, `FromUsing`, `Search`, `SearchLimit`; same on `RelationField` |
| Nested and files (`admin/fields_nested.go`) | `Repeater` (`Summary`, `Collapsible`, `MinItems`, `DefaultItems`), `Relation` (`Creatable`, `Query`, `LabelColumn`), `Upload` (`Crop`, `CropCircle`, `ConvertTo`, `MaxFiles`, `Reorderable`, `SaveUsing`), `Media` (library picker: `Variant`, `Collapsible`, `Reorderable`), `Richtext` (`Images`, `Embeds` with `NewEmbed`, tables, dividers, alignment) |
| Every field (`admin/field.go`) | `HelperText`, `Tooltip`, `Default`, `ColumnSpan`, `Copyable`, `Nullable`, `MarkAsRequired`; `Prefix`/`Suffix` on text, number, select and relation |
| Rename or swap fields in a tree | `Rename`, `ReplaceRules` (`admin/field.go`), `ReplaceFields` (`admin/replace.go`) |
| A field kind of your own | `InitField`, `FieldBase`, `S.Field`, `NewCustomField` (`admin/s.go`) + a client component in `Panel.ClientPlugins` |

## Layout and display

| Can | Where |
| --- | --- |
| Sections with aside, columns, collapse, header actions, link | `S.Section` (`admin/layout.go`) |
| Grid, row, stack, flex, aside column, collapsible block | `S.Grid`, `Row`, `Stack`, `Flex`, `Aside`, `Collapsible`; `ColSpan`, `ColStart` |
| Tabs with icon, badge, active tab | `S.Tabs`, `S.Tab` (`TabSpec`) |
| Action rows, groups, dropdowns | `S.ActionsRow`, `ActionsGrid`, `ActionGroup`, `Dropdown` |
| Read-only blocks: text, sanitized HTML, markdown, alert, image, richtext, key-value, typed value | `S.DisplayText`, `DisplayHtml` (`Trusted`), `Markdown`, `DisplayAlert`, `DisplayImage`, `DisplayRichtext`, `DisplayKeyValue`, `DisplayValue` (`admin/blocks.go`) |
| Stats with delta, trend, sparkline, polling, params | `S.Stat` (`admin/widgets.go`) |
| Charts with series, params, polling | `S.Chart` |
| Simple lists | `S.List`, `S.ListItem` |

## Tables (`admin/table.go`, `admin/column.go`, `admin/table_model.go`)

| Can | Where |
| --- | --- |
| Table of a model | `S.TableFor[T]`; any other source: `TableBuilder.Source`, `Driver` |
| Rows a user may see, everywhere at once (counts, tabs, export, actions) | `TableBuilder.Scope`, `Tab.Scope` |
| Search, per-column search | `TableBuilder.Searchable`, `Column.Searchable`, `IndividuallySearchable` |
| Filters: in a modal, inline or an aside; applied on a button; collapsed | `Filters` (any fields), `FiltersIn`, `DeferFilters`, `FiltersCollapsed`, `FiltersFormColumns` |
| Tabs with counts | `Tabs`, `NewTab(...).Count()` |
| Grouping, collapsible groups | `Groups(column, GroupOpts{Collapsible, Collapsed})` |
| Summaries per column | `Column.Summarize(SummarySum(), …)` |
| Drag reordering, custom write | `Reorderable(column, using)` |
| Live refresh | `Poll(seconds)` |
| Row click, record links, new tab | `RowClick`, `RecordURL`, `OpenRecordURLInNewTab` |
| Columns: sticky, toggleable, hidden on narrow tables, wrap, line clamp, tooltip, description, copy | `Column.Sticky`, `Toggleable`, `VisibleFrom`, `Wrap`, `LineClamp`, `TooltipUsing`, `DescriptionUsing`, `Copyable` |
| Column kinds: date, money, badge, enum, icon map, image, colour, link | `Column.Date`, `Money`, `Badge`, `Enum`, `IconMap`, `Image`, `Color`, `Link` |
| Inline edit in the table | `Column.Toggle`, `TextInput`, `SelectColumn`, `NumberInput` + `Rules`, `OnSave` |
| Related and computed columns | `Column.Related`, `Computed` |
| Export CSV/XLSX | `S.ExportAction` (`admin/actions_prebuilt.go`), `Column.Export` |
| Soft deletes with trash tab, restore, force delete | `S.SoftDeletes` (`admin/actions_prebuilt.go`, `admin/actions_record_trash.go`) |
| Empty state, toolbar, pagination | `EmptyState`, `Toolbar`, `Paginate`, `SimplePagination` |

## Actions and effects (`admin/action.go`, `admin/actions_typed.go`, `admin/actions_prebuilt.go`)

| Can | Where |
| --- | --- |
| Page, row and bulk actions, typed record | `S.Action`, `S.RowAction[T]`, `S.BulkAction[T]` |
| Ready-made CRUD | `S.CreateAction`, `EditAction`, `ViewAction`, `DeleteAction`, `BulkDeleteAction`, `ReplicateAction`, `SaveAction`, `SaveCancel` |
| Confirm, modal form, slide-over, width | `ActionBuilder.Confirm`, `Modal`, `SlideOver`, `ModalWidth` |
| Submit another form on the page | `ActionBuilder.Submit` |
| Keyboard shortcut, badge, tooltip | `Keybinding`, `Badge`, `Tooltip` |
| Per-action authorization | `ActionBuilder.Authorize` |
| Effects | `NewEffects().Notify`, `Redirect`, `RefreshTable`, `ResetForm`, `CloseModal`, `SetFormData`, `HaltModal`, `CopyToClipboard` |
| Client-only behaviour | `ActionBuilder.Custom` (a client handler; the effect set stays closed) |

## Changing a page you did not write (`admin/modify.go`, `admin/modify_view.go`, `admin/modify_data.go`)

`panel.Modify("cms.dashboard", func(p *admin.Page) { p.EditView(...) })` edits a
package's page on every request: find nodes by key (`View.Section`, `Field`,
`Action`, `Tab`, `Node`, a table's columns), insert, replace, remove, wrap, change
a table's query, and save the host's own fields beside the form (`FormEdit`).
Give a section `.Key(...)` when hosts should reach it; that key is API.

## Media, notifications, packages

- **Media library** (`admin/media.go`, `admin/media_*.go`): `Panel.Media`, `MediaLibraryPage`, `S.MediaLibrary`; variants per profile, URL import, SVG sanitizing, `tbtop:media-regenerate`.
- **Notifications** (`admin/notifications.go`): `NewNotification(...).SendTo`, stores `MemoryNotifications` and SQL (`admin/notifications_sql.go`), bell via `S.Notifications`.
- **Package** (`admin/extend.go`, `admin/package.go`): `ExtendPanel` adds a library's pages; `SkillsPackage` ships its skills; `PanelGate` for entry.
- **Auth pages** (`admin/adminauth/`): `adminauth.Auth[U]` in `Panel.Packages` adds sign-in, reset, verify, profile, two-factor (`TwoFactorMigration`).
- **MCP** (`admin/mcp/`): `mcp.New(panel, mcp.Config{...})`; codemode `run` with `mcp.Codemode` (`codemode.go`); extra operations with `mcp.NewAPI`, `NewRegistry`, `Ops` (`ops_builder.go`, `where.go`).
- **Generators**: `go run . make:tbtop-resource Post` writes `panel/posts.go` from the table (`admin/make_resource.go`); a fresh app gets its panel from `go run github.com/DiVotek/tbtop/packages/go/cmd/tbtop install`.

## Testing (`admin/admintest/`)

`admintest.New(...)` visits pages, fills and submits forms, opens modals, runs
row and bulk actions and reads tables through the real endpoints, so gates,
`Authorize` and validation run. Every panel gets one
`admintest.New(...).CheckPages(panel, params)` test.

## Keep in mind

- Scope narrows rows; per-row authorization goes there, not in the column list.
- Duplicate names of forms, tables or actions panic at build time.
- A table with `Reorderable` draws no group headers while rows can be dragged: put `Groups` and dragging on different tabs.
- The default reorder write stores each row's index on the current page; a paginated table needs `Reorderable(column, using)` or one page, or pages collide.
- `S.SoftDeletes` adds Restore and Force delete to every row, live ones too (the server refuses them there): call it after the table's own `Tabs`, `RowActions` and `BulkActions`.
- This skill is written by `skills:install` from the installed module. Rerun it after an upgrade; edit the app's own skills, never this copy.
