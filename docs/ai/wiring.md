# Wiring: PHP → HTTP → React

> See [./README.md](./README.md) for the overall map. This document owns the HTTP
> endpoint inventory, the transport split, the contract gate, and the client
> extension API.

The DSL emits JSON; the client renders it; these endpoints + this transport rule
+ this contract gate are the seam between the PHP and React worlds.

---

## The transport rule (read this first)

Mixing the two transport modes is **the #1 wiring mistake** — it produces
confusing errors that are hard to trace.

| Category | Examples | Transport | Laravel side | Client side |
|---|---|---|---|---|
| **Persistence** | form submit, page navigation, locale switch | Inertia (`router.post`) | returns redirect + flash; errors land in the native errors bag | `useForm`, `router.post`, `router.get` |
| **Sub-page interactivity** | table refetch, chart data, async-select, relation search, upload, media manager | Plain JSON endpoint | returns `JsonResponse` | `fetch` / `axios`, result handled locally without a page transition |

**Failure symptom when mixed:** using a plain JSON endpoint for a form submit
(or vice versa) causes Inertia's error bag and flash props to be absent,
redirect behavior to break, or a JSON blob to render as a full page — all
without a clear error message pointing at the cause.

---

## Endpoint inventory

All routes are registered under the panel's prefix and name namespace
(`tbtop.{panelId}.*`). Page-scoped routes carry the page's own slug as a
further prefix and as part of the route name (`{slug}.*`).

Route file: `packages/php/routes/admin.php`

### Panel-level routes

| Method | Path pattern | Route name | Controller | Transport | Response shape |
|---|---|---|---|---|---|
| `GET` | `{prefix}/` | *(unnamed)* | closure | 302 redirect | Sends the panel root — the logo link target — to the panel's home page. Default panel only, and only when a page qualifies as home |
| `POST` | `{prefix}/locale` | `tbtop.{panel}.locale` | `LocaleController` | Inertia-compatible redirect | `redirect()->back()` |
| `POST` | `{prefix}/logout` | `tbtop.{panel}.logout` | `LogoutController` | Inertia-compatible redirect | Logs out the panel's guard, invalidates the session, redirects to `{prefix}` (the host's guest redirect takes it to login). An expired-session POST (419) redirects the same way |
| `GET` | `{prefix}/verify-email/{id}/{hash}` | `tbtop.{panel}.{slug}.verify` | `VerifyEmailController` | 302 redirect | The signed link in the verification mail. Registered only while the panel serves an `EmailVerificationPage` subclass, at that page's path, under `signed` + `throttle:6,1`. Marks the signed-in user verified (`Verified` event), flashes a toast and redirects to the URL the user was sent away from, else `{prefix}`. A bad signature, another user's link, or a hash of an old email answers 403 |
| `GET` | `{prefix}/{any}` (fallback) | `tbtop.{panel}.fallback` | `PanelErrorController` | Inertia page `admin/error` (404) | `{status: 404, title, message}` + the shared `tbtop` chrome props |
| `POST` | `{prefix}/{mcp path}` (default `mcp`) | `tbtop.{panel}.mcp` | `TbtopMcpServer` (laravel/mcp) | JSON-RPC (MCP streamable HTTP) | MCP `tools/call` results for `search` / `query` / `execute`. Only when the panel calls `mcp()`; runs `[SetCurrentPanel, ValidateMcpOrigin, ...mcp($middleware), SetAdminLocale]` instead of the panel stack. `GET`/`DELETE` on the same path answer 405 — see [MCP server](#mcp-server) |

**Panel 404s.** Two paths lead to the `admin/error` page, both rendered by
`PanelErrorPage` inside the panel chrome: the per-panel `Route::fallback()` above (an
unknown URL under the prefix), and a `NotFoundHttpException`/`ModelNotFoundException`
raised while a panel is bound — e.g. `findOrFail()` inside a page's `view()` — caught by
the renderable that `AdminServiceProvider` registers. JSON clients (`Accept:
application/json`, i.e. the table/select/upload endpoints) and requests outside every
panel keep the app's own 404. The client resolves `admin/error` to the exported
`AdminErrorPage` (see `apps/demo/resources/js/admin.tsx`).

**Signed-in user.** The shared `tbtop.user` prop is the panel guard's user as the model
serializes it (`toArray()`), `null` for a guest. The model's `$hidden` is the only filter:
anything not hidden reaches every page's HTML. The client reads only this prop.

### Auth pages

The package owns no auth routes. `php artisan admin:install --auth` publishes
`app/Admin/Pages/Auth/{LoginPage,ForgotPasswordPage,ResetPasswordPage,ProfilePage,EmailVerificationPage}.php`, each an empty
subclass of `Tbtop\Admin\Auth\*`; override a hook there or delete the file. `--profile`
publishes `ProfilePage` alone, for a host that signs users in through its own screens. They are
ordinary page routes (`{prefix}/login`, `{prefix}/forgot-password`,
`{prefix}/reset-password/{token}`; names `tbtop.{panel}.login-page` etc.), public through
`middleware(): ['web', RedirectSignedInUsers::class]` — not the panel stack, which may hold an access
check; override `middleware()` in the subclass to add an allowlist — hidden from MCP, never the panel home.

- **Where the pages go.** `--panel=<id>` publishes one panel's pages into a directory no
  other panel owns (discovers, or serves a page from): `app/Admin/Pages/Auth` while no other
  panel owns it and this panel discovers it or discovers nothing; else `Auth/` under the
  panel's first `discoverPages()` root, so a panel whose roots leave out `app/Admin/Pages`
  gets its pages discovered as written; else `app/Admin/{Id}/Pages/Auth` (the panel id in
  StudlyCase: `ops-admin` → `OpsAdmin`), with a `discoverPages()` hint. When another panel still owns that directory, the command refuses
  and writes nothing.
- **Guard.** Sign-in uses the panel's guard, never the app default.
- **Guests.** The host points Laravel's guest redirect at the panel login in
  `bootstrap/app.php` — without it a guest hits `route('login')` and gets a 500:
  `$middleware->redirectGuestsTo(fn () => \Tbtop\Admin\Auth\LoginPage::currentUrl() ?? '/admin/login');`
  `LoginPage::currentUrl()` resolves the login of the panel the request belongs to.
- **Hooks.** `LoginPage`: `credentials()`, `afterAuthenticated()` (return a URL to divert,
  e.g. to a 2FA challenge), `redirectTo()`, `throttleKey()`, `maxAttempts()`.
  `ResetPasswordPage`: `passwordRules()`. The cores — `authenticate()`, `sendLink()`,
  `resetPassword()` — are protected: call them from a rebuilt `view()`, or wrap via `parent::`.
- **Profile.** `ProfilePage` (`{prefix}/profile`) is not public: it sits on the panel's
  `authStack()` and edits the panel guard's user. One form holds name and email: a new email
  needs the current password, or a hijacked session could redirect password resets. The other
  changes the password and needs the current one. Wrong current passwords are throttled five
  a minute per user across both forms. A password change keeps this session and signs the
  others out (see Other sessions). While the panel serves a subclass, the user menu gets a
  "Profile" entry ahead of `userMenuItems()`; delete the file and both go. Hooks:
  `profileForm()`, `passwordForm()`, `profileRules()` (default: a new email must be
  lowercase, unique on the user model's connection and table), `passwordRules()`; append
  sections in `view()` after `parent::view()`. A changed email on a `MustVerifyEmail` user is
  marked unverified and, while the panel serves an `EmailVerificationPage`, mailed a link to
  the new address. Needs an Eloquent user with `name`, `email` and `password`.
- **Two-factor.** `admin:install --2fa` publishes the auth pages plus
  `TwoFactorChallengePage` (`{prefix}/two-factor-challenge`) and a migration for Fortify's
  columns (`two_factor_secret`, `two_factor_recovery_codes`, `two_factor_confirmed_at`) plus
  `two_factor_last_used_step`; it adds only the missing ones, so Fortify-enrolled users keep
  their factor. Needs `composer require pragmarx/google2fa bacon/bacon-qr-code`, and the two
  secret columns in the user model's `$hidden`; don't give them a cast, the package encrypts
  them itself. While the panel serves the challenge page: the profile page shows a
  "Two-factor authentication" section (turn on with the current password, scan the QR code,
  confirm with the first code; eight recovery codes shown once; new codes and turning off
  take a code); the login checks the password without signing in a user who has a factor
  and parks them for the challenge (TOTP or recovery code, five tries a minute, then the
  password again; a parked sign-in lasts ten minutes and ends if the password changes; the "remember me" choice carries
  over); `RequireTwoFactor` in `authStack()` (after `AuthenticateSession`, before
  `RequireVerifiedEmail`) sends any session that has not passed (one a remember cookie restored,
  say) to the challenge, and answers JSON with 403; logout stays open, and a page whose own
  `middleware()` leaves out `authStack()` opts out. The pass belongs to
  the user who earned it in this session. `LoginPage::afterAuthenticated()` runs for a user
  with a factor once the code passes, signed in by then; a URL it returns wins over the
  challenge page's own `redirectTo()`. Delete the
  challenge page to turn it all off.
- **Email verification.** `EmailVerificationPage` (`{prefix}/verify-email`) is opt-in twice:
  the panel serves a subclass, and the user model implements Laravel's `MustVerifyEmail`
  (with an `email_verified_at` column). Then `authStack()`'s last middleware,
  `RequireVerifiedEmail`, sends an unverified user from every panel page to it (a JSON
  request gets 403); the page itself, the profile (to fix a mistyped address) and logout
  stay open. The page is chrome-less: a button mails the link (six a minute per user,
  `maxAttempts()`), plus profile and sign-out. The link is a temporary signed URL valid for
  `auth.verification.expire` minutes (default 60), sent as `VerifyEmailNotification` with
  the URL baked in, so Laravel's `VerifyEmail::createUrlUsing()` and the skeleton's
  `verification.*` routes stay the host's. Nothing is mailed on sign-in: a user created by
  an admin asks for the link from the page. To send one from host code (after a host-side
  registration, say): `EmailVerificationPage::sendVerificationLink($user)` — false when
  the current panel serves no subclass. Delete the file and the check goes with it.
- **Password broker.** `PanelConfig::passwordBroker('admins')`; null uses the app default.
  A panel guard on a non-default provider needs its own broker in `config/auth.php`.
- **Other sessions.** `authStack()` holds Laravel's `AuthenticateSession` (after
  `auth:{guard}`), so a password change — a reset or any host-side update — signs every other
  session out on its next panel request; a remember cookie is rotated with the reset. A page
  that returns its own `middleware()` without spreading `authStack()` opts out.
- **Reset mail.** Sent as `ResetPasswordNotification` with the panel reset URL baked in;
  Laravel's global `ResetPassword::createUrlUsing()` is left alone for the host's own links.
- **Assumes** a user model with `email` and `password`, and the skeleton's
  `password_reset_tokens` table.

### Media manager routes (prefix: `{prefix}/api/media`, name: `tbtop.{panel}.media.*`)

**Securing the media API.** By default every user who passes the panel's middleware can
list, upload, import, edit, replace and delete every media item and folder. To restrict it,
name a Gate ability on the panel — `$panel->mediaGate('manage-media')` — and define it in the
host (`Gate::define('manage-media', fn ($user) => $user->is_admin)`). Every route below then
runs behind `can:manage-media` and answers 403 to a user who fails it. The check is
all-or-nothing per panel: there is no per-item ownership. The media picker and library UI
still render for such a user; their requests are refused.

| Method | Path pattern | Route name | Controller | Transport | Response shape |
|---|---|---|---|---|---|
| `GET` | `/api/media` | `media.index` | `MediaController@index` | JSON | `{data: MediaItem[], folders: MediaFolder[], total, page, perPage}` — query: `perPage` (≤200), `page`, `search`, `folder` (empty = root), `sort`, `dir`. `folders` lists the child folders of the current level, never paginated |
| `POST` | `/api/media/upload` | `media.upload` | `MediaUploadController` | JSON | `MediaItem` (201) |
| `POST` | `/api/media/import-url` | `media.import-url` | `MediaImportController` | JSON | `MediaItem` (201) |
| `GET` | `/api/media/{id}` | `media.show` | `MediaController@show` | JSON | `MediaItem` |
| `GET` | `/api/media/{id}/download` | `media.download` | `MediaDownloadController` | file stream | attachment response for the stored file |
| `PATCH` | `/api/media/{id}` | `media.update` | `MediaController@update` | JSON | `MediaItem` |
| `POST` | `/api/media/{id}/replace` | `media.replace` | `MediaReplaceController` | JSON | `MediaItem` |
| `DELETE` | `/api/media/{id}` | `media.destroy` | `MediaController@destroy` | JSON | `204 No Content` |
| `GET` | `/api/media/folders` | `media.folders.index` | `MediaFolderController@index` | JSON | `FolderItem[]` |
| `POST` | `/api/media/folders` | `media.folders.store` | `MediaFolderController@store` | JSON | `FolderItem` (201) |
| `PATCH` | `/api/media/folders/{id}` | `media.folders.update` | `MediaFolderController@update` | JSON | `FolderItem` |
| `DELETE` | `/api/media/folders/{id}` | `media.folders.destroy` | `MediaFolderController@destroy` | JSON | `204 No Content` or `{message}` (409 if non-empty) |

### Notification routes (prefix: `{prefix}/api/notifications`, name: `tbtop.{panel}.notifications.*`)

Back the header bell (`$s->notifications()`). Every route is scoped to the
authenticated notifiable — a foreign notification id answers 404, never 403.
Polling interval comes from `PanelConfig::notificationsPolling($seconds)`,
defaulting to 30 seconds; pass `null` explicitly to disable polling. The client
still fetches once on mount and each time the bell opens; mark-read/remove/clear
are applied optimistically and never refetch.

| Method | Path pattern | Route name | Controller | Transport | Response shape |
|---|---|---|---|---|---|
| `GET` | `/api/notifications` | `notifications.index` | `NotificationsController@index` | JSON | `{data: NotificationItem[], unreadCount: int}` |
| `POST` | `/api/notifications/{notification}/read` | `notifications.read` | `NotificationsController@markRead` | JSON | `204 No Content` |
| `DELETE` | `/api/notifications/{notification}` | `notifications.destroy` | `NotificationsController@destroy` | JSON | `204 No Content` |
| `DELETE` | `/api/notifications` | `notifications.clear` | `NotificationsController@destroyAll` | JSON | `204 No Content` |

Authoring side is plain Laravel plus a thin builder — see
[api/notifications.md](./api/notifications.md):

```php
Notification::make()->title('Import finished')->success()
    ->actions([NotificationAction::make('View')->url('/admin/imports/12')])
    ->sendToDatabase($user);
```

The payload is stored in the database and rendered page-independently, so a
notification action is a **link only** — it can never carry a server closure.

### Page-scoped routes (registered per-page via the page class's `slug()`)

| Method | Path pattern | Route name | Controller | Transport | Response shape |
|---|---|---|---|---|---|
| `GET` | `{page-path}` | `{slug}` | `PageController@show` | Inertia | Inertia page `admin/page` with props: `{slug, title, layout, structure, data, breadcrumbs?}` |
| `POST` | `{page-path}/forms/{tbtopForm}` | `{slug}.form` | `FormSubmitController` | Inertia | `redirect()->back()` + `Inertia::flash('tbtop.effects', […])` |
| `POST` | `{page-path}/actions/{tbtopAction}` | `{slug}.action` | `ActionController` | JSON | `{effects: Effect[]}` |
| `POST` | `{page-path}/actions/{tbtopAction}/data` | `{slug}.actionData` | `ActionDataController` | JSON | `{data: <query result>}` |
| `GET` | `{page-path}/tables/{tbtopTable}` | `{slug}.table` | `TableController` | JSON | `{data: {data: Row[], total, page, perPage, tabCounts?}}`; a `simplePagination()` table sends `hasMore` (bool) in place of `total` |
| `GET` | `{page-path}/data/{tbtopData}` | `{slug}.data` | `DataController` | JSON | `{data: <query result>}` |
| `POST` | `{page-path}/select-create/{tbtopField}` | `{slug}.selectCreate` | `SelectCreateController` | JSON | `{value, label}` |
| `POST` | `{page-path}/select-options/{tbtopField}` | `{slug}.selectOptions` | `SelectOptionsController` | JSON | three modes, picked by the body: `{search}` → `{options: [{value, label, display?}]}` · `{value}` → `{option: {value, label}\|null}` · `{values: []}` → `{options: [...]}` (resolve many saved values in one round-trip) |
| `POST` | `{page-path}/tables/{tbtopTable}/filters/{tbtopFilter}/options` | `{slug}.tableFilterOptions` | `TableFilterOptionsController` | JSON | same responder and shape as `selectOptions`, for an async `select()->query()` used as a table filter |
| `POST` | `{page-path}/daterange-ranges/{tbtopField}` | `{slug}.daterangeRanges` | `DaterangeRangesController` | JSON | `{ranges: [{from?, to?}]}` — re-runs `disabledRanges()` with the posted `{deps}` |
| `POST` | `{page-path}/relation-search/{tbtopField}` | `{slug}.relationSearch` | `RelationSearchController` | JSON | search mode: `{options: [{value, label}]}` · resolve mode: `{option: {value, label}\|null}` |
| `POST` | `{page-path}/relation-create/{tbtopField}` | `{slug}.relationCreate` | `RelationCreateController` | JSON | `{value, label}` — validates the `creatable()` mini-form, saves the related record; `{deps}` reach the closure filtered to `dependsOn()` |
| `POST` | `{page-path}/live-region/{tbtopRegion}` | `{slug}.liveRegion` | `LiveRegionController` | JSON | `{nodes: Node[]}` — re-runs the region's render closure with `{deps}` filtered to its `dependsOn()` list |
| `POST` | `{page-path}/uploads/{tbtopField}` | `{slug}.upload` | `FieldUploadController` | JSON | `{data: {path, url}}` |
| `GET` | `{page-path}/uploads/{tbtopField}/view` | `{slug}.uploadView` | `FieldUploadViewController` | signed URL | streams private file |

`{tbtopField}` is the field's name, or for a field inside a repeater its dotted path from the top-level field (`rows.product`, nested `rows.parts.product`), with no row index: same-named fields of two repeaters each answer for their own field. The client builds the path; a bare name finds the first field so named.
| `POST` | `{page-path}/cells/{tbtopTable}/{tbtopColumn}` | `{slug}.cell` | `EditableColumnController` | JSON | `{effects: Effect[]}` |
| `POST` | `{page-path}/tables/{tbtopTable}/reorder` | `{slug}.tableReorder` | `TableReorderController` | JSON | `{effects: Effect[]}` (refreshTable) |
| `GET` | `{page-path}/tables/{tbtopTable}/export/{tbtopAction}` | `{slug}.tableExport` | `TableExportController` | file | streamed CSV or XLSX (`attachment`); 422 JSON `{message}` over `maxRows` or for an unoffered `format` |

**`RelationSearchController` modes** — distinguished by request body: send
`{search: string}` for a search, or `{value: string}` to resolve a single
known value to its label.

**Modal data query (`actionData`)** — a modal action that calls `->query(fn,
needs)` emits `query: true` + `queryNeeds: [...]` on its modal `spec`. The
client fetches the `.../actions/{name}/data` endpoint on open and feeds the
result to the modal body (a form prefills from it — returned keys must match
field names). `query`/`queryNeeds` are part of the modal branch of
`actionSpec` in the schema. The prebuilt `EditAction` (`Dsl\Actions`) wraps
this whole shape.

**Row reordering** — `TableBuilder::reorderable('sort_order')` emits
`options.reorder: {column}` on the table node and makes that column the default
sort (so a no-sort reload returns the persisted order). The client mounts a
dnd-kit drag context only while reordering is *allowed*: no sort (or sort ==
`{column}:asc`), no active filters/search, and the default tab — otherwise the
handles hide and a disabled-grip hint is shown (Filament behaviour). On drop the
client POSTs `{ids: [...]}`; `TableReorderController` validates every id is
inside the table's query scope (rejects 422 otherwise — the reorder analogue of
the editable-cell scope guard), then writes each id's index to `column` in one
transaction. Hitting a non-reorderable table is a 422.

**Table export** — `ExportAction::make($s)` in a table's `headerActions()` or
`bulkActions()` serializes as a `custom` action with handler `tbtop.export` and
params `{formats, maxRows, filename?}`; the client turns it into a modal with
a column picker and fetches `.../tables/{table}/export/{action}` with the
table's state (`tab`, `search`, `colSearch`, `filters`, `sort`/`dir`) plus
`format`, `columns[]` and, for a selection, `ids[]`. The endpoint 404s unless
the action is a reachable, authorized ExportAction of that same table; it
counts the rows first and refuses over `maxRows`, then streams. `ids[]` only
narrow the table's own query. A column's `export()` call adds
`export: {label?, on?: false}` to its wire entry; `as:` stays on the server.

**Bulk selection** — an action with `needs: ['selection']` run from a table also
sends `payload.bulk = {table, all}`: the table it ran from. `BulkSelection`
resolves it only when the action sits in that table's `bulkActions()` (a group,
a dropdown or a bulk modal's submit included) and the table's query is a
builder; then `$ctx->records()` is that query narrowed to `payload.selection`.
After "Select all N" the client sends `all: true` and `query`, the table's
state as its own fetch encodes it (`tab`, `search`, `colSearch[…]`,
`filters[…]`, `sort`/`dir`, no page window). The server replays it through
`TableQuery::applyState()` (trimmed, empty strings as null, like the table's GET),
fills `$ctx->selection` with every matching key (PHP reads them on first access, so a
`records()`-only handler never loads them) and sets `$ctx->allMatching`.
For any other action (a header action that reads the selection, a bulk
action of another table) `bulk` is ignored, `all` included: it gets the
checked keys, never more, and no `records()`. Node: `withBulkSelection()` in
`server/bulkSelection.ts`, same rules. The structure schema is unchanged:
the offer needs only the `total` the table already sends.

**Form submit effects** — `FormSubmitController` flashes a `tbtop.effects`
array via `Inertia::flash`. The effect set is closed; see
[./authoring-pages.md](./authoring-pages.md) for the full catalog.

### MCP server

`PanelConfig::mcp()` exposes a panel to AI agents (Claude Desktop, OpenAI, …) over
[MCP](https://modelcontextprotocol.io). It needs `composer require laravel/mcp`; enabling it
without the package throws at route registration. **The MCP server needs Laravel ≥ 12.41**:
laravel/mcp 1.x requires `illuminate/json-schema ^12.41.1`, so an older Laravel 12 patch
must be updated first.

```php
return $panel
    ->id('admin')
    // required: the route's whole auth + access stack; the host issues the tokens.
    // throttle after auth limits per user, not per IP.
    ->mcp(['auth:sanctum', 'abilities:tbtop-mcp', 'role:admin', 'throttle:60,1']);
    // ->mcp([...], path: 'agent') serves it at {prefix}/agent instead
```

- **Auth is yours, and the stack is separate.** The MCP route runs
  `SetCurrentPanel` and `ValidateMcpOrigin`, then exactly the middleware you pass, then
  `SetAdminLocale`. The
  panel's `web` + `auth:{guard}` stack does not run: it would reject a bearer token (401)
  and a non-browser POST (419). Use stateless token auth (Sanctum, or Passport with
  `Mcp::oauthRoutes()`); a Sanctum ability (`abilities:tbtop-mcp`) keeps the user's other
  tokens, such as a mobile app's, out of the admin. `mcp()` has no default and an empty
  list throws. **Repeat the panel's role checks in `mcp()`** — panel middleware does not
  run for MCP calls. **Put a page's own restriction in `Page::can()`, not
  `Page::middleware()`**: gates (`Page::can()`, `->authorize()` on actions, `when()`)
  live in the controllers and run for MCP; page middleware is for transport (public
  pages, sessions) and does not.
- **Three tools.** `search` is an index: every page, and for each page without route
  params its executable ids (with kind and label) and table names. `search(page, params)`
  describes one page: each executable's arguments (fields, rules, `help` from
  `helperText()`) and its tables. `query` reads
  a table's rows (the table endpoint's payload: the record key and the formatted visible
  columns) — read-only. `query` also lists the choices of a field or filter `search()`
  marks `options: "dynamic"`: `executable` + `field` (with `deps` for the names in the
  field's `dependsOn`) or `table` + `filter`, answering `{options: [{value, label}]}` as the
  UI's type-ahead would. `execute` runs an
  executable by id `{page-slug}:{name}` — always annotated destructive, so the MCP client
  asks for confirmation.
- **Same controllers, no middleware.** `query`/`execute` call `TableController`,
  `ActionController` and `FormSubmitController` in-process with a request bound to the
  page's own route, so gates, reachability and validation are the UI's. Validation
  failures come back as errors keyed by field; nothing runs. Every tool error is JSON
  `{message, errors?}`; an unexpected exception, or an HTTP status >= 500, is reported to
  the log and answered `Server error; see the application log.` without its text, while an
  HTTP 4xx message is passed on. A form's effects are read from its `tbtop.effects` flash; a handler
  that returns a URL reports `redirect`, plus the `page`/`params` it opens when it is a page
  of this panel. `search(page, params, values: true)` adds each form's current `values` (what
  the UI prefills), so an agent can resend the fields it keeps; without the flag they are
  left out, as they are the bulk of a record form.
- **Files by URL.** An `upload` or `media` field takes `{"url": "https://…"}` (media also
  `alt` and `name`), a list of them for a multiple field, mixed with stored values. Before
  validation the server downloads it through the media import's SSRF guard and size cap,
  then stores it as the field's own upload endpoint would (an upload: a path issued to the
  call; media: imported into the library, id). A media field needs the panel's
  `mediaGate()` ability, like the library's import endpoint; without it the field is excluded.
- **What is exposed.** Everything the user can do, minus `->mcp(false)` on an action and
  `Page::mcp(): false` on a page (server-only; never on the wire). `custom` client-only
  actions, and `media` fields of a user the `mediaGate()` refuses, are listed as excluded
  with a reason — inside a repeater too, under the row name (`sections.*.image`); so
  is a form (or an action submitting it) whose every field is excluded, or — when the form
  is validated (an `onSubmit` form, an action without `->withoutValidation()`) — one with a
  required excluded field: a rule key of the field holding `required` without `sometimes`
  (in a repeater, only when the repeater is required or has `minItems`).
  An edit form whose file already exists stays executable with `->required()->rules('sometimes')`.
  `execute` refuses input that changes an excluded field instead of passing it to the handler,
  and a file field value that is neither `{url}` nor stored; the stored value sent back
  unchanged (a repeater row resent whole) passes.
  A `richtext` value is checked before the handler: a Lexical state `{root: …}` whose nodes
  are the editor's own types with the keys Lexical reads on import, per locale and per row.
  `search()` lists the node types and each embed kind with its `data` fields.
  The media library block and drag-reorder tables run in the browser; `search()` lists
  them as excluded (`{page}:mediaLibrary`, `{page}:{table}.reorder`) and `execute` refuses them.
- **Refusals, not silent ignores.** `execute` refuses a call missing what the action
  `needs` (`selection: []` counts as missing, `form: {}` as sent) and a `row` without its
  `id` — a key is an int or a non-empty string, in `row` and in `selection` alike. `query` checks the page gate first, then refuses a `sort`, `perPage`,
  filter, `columnSearch` column or table-wide `search` that `search()` does not list for the
  table (`sortable` there includes the default-sort field), a `dir` other than `asc`/`desc`,
  and search text that is not a string or number; `dir` alone sorts by the default-sort field. Extra arguments that change nothing (`row` on a form) pass.
- **Curate what the agent sees.** Every server action is an executable, including UI
  plumbing: a modal's Cancel/Close handlers, a quick-create next to the full create page.
  Mark those `->mcp(false)` — the agent picks from the list, and noise costs it context
  and choice. Public pages (login, 2FA challenge) stay listed; hide them with
  `Page::mcp(): false` — a sign-in flow that needs a browser session fails over MCP's
  stateless token auth (the demo hides `LoginPage` and `TwoFactorChallengePage`).
- **Origin is checked, as the MCP transport requires.** A request without an `Origin`
  header (Claude Desktop, Cursor, CLI clients) passes. A browser `Origin` must be the
  origin of `app.url` (never the request's `Host`, which a rebound request controls) or
  listed in `->mcpAllowedOrigins(['https://agent.example.com'])`; any other
  gets `403` before auth runs, which stops DNS-rebinding and cross-site calls.
- A page may not use the MCP path, or the slug `mcp` (the route name), in a panel with MCP on.

#### Threat model

The agent is trusted to act for its user, but what it reads and what it is sent are not.

- **It has the user's whole reach.** A token can do everything its user can do in the UI,
  and every `query` row and `search` value goes into the context of the agent's model
  provider. Issue a dedicated, least-privileged user or role for agents when the full
  admin role is too much, one token per client, with an expiry
  (`sanctum.expiration`), and revoke it when the client goes away.
- **`$ctx->row` and `$ctx->selection` are client input** — from the browser and from an
  agent alike: the agent can send any row it likes, not just one `query` returned. A row
  or bulk handler must re-load records by key through the same scope the table queries
  (tenant, owner, soft-delete) and authorize them, and must not trust any other row field:

  ```php
  $s->action('archive')->handle(function (ActionCtx $ctx): Effects {
      $post = Post::query()->whereBelongsTo($ctx->user, 'author')->findOrFail($ctx->key());
      Gate::forUser($ctx->user)->authorize('update', $post);
      $post->update(['archived_at' => now()]);

      return Effects::make()->notify('Archived');
  }, needs: ['row']);
  ```

- **Data can carry instructions (prompt injection).** A record's text — a customer
  message, a product description — reaches the model as tool output and may tell it to
  run something. `execute` is always annotated destructive: keep confirmation on in the
  client for every `execute` call (no "always allow"), hide actions an agent should never
  run with `->mcp(false)`, and keep irreversible ones behind `->authorize()` for roles
  agents do not get.

#### Connect a client

1. **Token auth in the host.** Install Sanctum (`php artisan install:api`), add
   `HasApiTokens` to the user model, and alias the ability middleware, which Laravel does
   not register by default:

   ```php
   // bootstrap/app.php
   ->withMiddleware(function (Middleware $middleware): void {
       $middleware->alias(['abilities' => \Laravel\Sanctum\Http\Middleware\CheckAbilities::class]);
   })
   ```

2. **Issue a token** with the ability the stack checks, and give its plain-text value to
   the user once (tinker, a console command, or a page action):

   ```php
   $token = $user->createToken('claude-desktop', ['tbtop-mcp'])->plainTextToken; // "1|…"
   ```

3. **Check the endpoint** before wiring a client — expect a JSON-RPC result, and `401`
   without the header:

   ```bash
   curl -s https://app.test/admin/mcp -H "Authorization: Bearer $TBTOP_TOKEN" \
     -H 'Content-Type: application/json' -H 'Accept: application/json, text/event-stream' \
     -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"curl","version":"1"}}}'
   ```

4. **Cursor** reads HTTP servers with headers from `~/.cursor/mcp.json` (or the
   project's `.cursor/mcp.json`); `${env:…}` keeps the token out of the file:

   ```json
   {
     "mcpServers": {
       "tbtop": {
         "url": "https://app.test/admin/mcp",
         "headers": { "Authorization": "Bearer ${env:TBTOP_TOKEN}" }
       }
     }
   }
   ```

5. **Claude Desktop** starts local (stdio) servers from `claude_desktop_config.json`, so
   bridge to the HTTP endpoint with `mcp-remote` (Node ≥ 18). Keep the header value in
   `env` — a space inside `args` breaks on some platforms:

   ```json
   {
     "mcpServers": {
       "tbtop": {
         "command": "npx",
         "args": ["-y", "mcp-remote", "https://app.test/admin/mcp", "--header", "Authorization:${TBTOP_AUTH}"],
         "env": { "TBTOP_AUTH": "Bearer 1|your-token" }
       }
     }
   }
   ```

   Restart Claude Desktop; the server shows up with the `search`, `query` and `execute` tools.

---

## Package configuration

`packages/php/config/tbtop-admin.php` (publish with
`php artisan vendor:publish --tag="tbtop-admin-config"` — **not** `admin:install`,
which publishes only the host wiring files).
It is heavily commented — read it directly for the authoritative detail. What
matters when authoring:

| Key | Why you'd touch it |
|---|---|
| `panels` | The list of `Panel` class-strings. **A panel that isn't here has no routes.** Everything else panel-shaped (prefix, guard, pages, locales, chrome) lives in that class's `configure()`, not in config. |
| `content_locales` / `default_content_locale` | The locales a `translatable()` field stores. Global on purpose — content locales describe the *data*, not a panel, unlike `PanelConfig::locales()`, which is the *UI* language. The default one drives which locale a field's base `rules()` validate. Dropping a locale from the list keeps its stored translations: a submit hands on that locale's value unvalidated, so turning it back on restores it. |
| `relation.search_cap` | Row cap for the relation-search endpoint; a field overrides it with `->searchLimit()`. |
| `media.disk` / `accept` / `max_size` | Media-library storage and what may be uploaded. `accept` takes fnmatch patterns; `max_size` is in **kilobytes** (Laravel validation units) — note the `Upload` field's own `maxSize()` is in **bytes**. |
| `media.conversions` / `profiles` | Variants generated per raster image, never upscaled: `profiles` is `name => [maxWidth, maxHeight]` (or a long form with per-profile format/quality/fit). Leave the height out (`[640]`) for a width-only responsive variant, skipped for an image no wider than it. `'fit' => 'cover'` fills the box exactly, cropped around the centre to its ratio (needs a height; Go: `Fit: admin.FitCover`). A JPEG's EXIF orientation is applied first, so phone photos come out upright, in variants, `convertTo` and the stored width/height. Defaults: `thumb` 320×320 plus webp `sm` 640, `md` 1024, `lg` 1600. Each variant lands in the media item's `sizes` with its url, width, height and mime. After changing profiles run `tbtop:media-regenerate`. |
| `media.url_import` | Timeout and an `allowed_hosts` allowlist for import-from-URL. Empty means any non-blocked host — the SSRF guard still applies. |

> **SVG is sanitized, not trusted.** Uploads are cleaned server-side by
> `Media\SvgSanitizer` keyed off file content (not the spoofable MIME), and
> `text/html` is refused regardless of `accept`. A custom `Upload::saveUsing()`
> bypasses that path — sanitize yourself if you take it.

### Artisan commands

| Command | What it does |
|---|---|
| `php artisan admin:install` | Publishes three host files — `resources/views/admin.blade.php`, `resources/js/admin.tsx`, `resources/css/admin.css` — and prints the steps it deliberately does **not** patch (Vite input list, `->rootView('admin')`, Tailwind v4, `npm install`, and the optional Inertia middleware step for a host whose `web` group has none). It does **not** publish the config; that is `vendor:publish --tag="tbtop-admin-config"`. `--force` overwrites existing files. `--auth` also publishes the [auth pages](#auth-pages) for one panel (`--panel=<id>` when several are registered) and prints the `redirectGuestsTo` step; `--2fa` does the same plus the [two-factor](#auth-pages) challenge page and its user-table migration. |
| `php artisan vendor:publish --tag="tbtop-admin-config"` | Publishes `config/tbtop-admin.php`. Migrations need no step — the provider declares `runsMigrations()`; publish them with `--tag="tbtop-admin-migrations"` only to customize them first. |
| `php artisan make:tbtop-page {name}` | Scaffolds a `Page` class. `--path=` sets the route URI, `--group=` the nav group, `--no-nav` omits nav registration, `--force` overwrites. The name must be a valid class identifier. Reports which panel discovers the new page, or tells you to register it with `pages()` when none does. |
| `php artisan make:tbtop-resource {model}` | Writes `app/Admin/Pages/{Models}/` for an Eloquent model: `IndexPage` (table with search, sort, edit and delete), `CreatePage`, `EditPage` and a `{Model}FormFields` trait, with fields, columns and rules read from the model's table (types, nullability, unique indexes, foreign keys, enum casts, translatable attributes; json columns become a TODO). It skips the key, timestamps, `password`, `remember_token`, `email_verified_at`, the model's `$hidden` attributes and any column mass assignment would drop (not in `$fillable`, or in `$guarded`); a model with neither keeps every column, and the command warns so you can drop the ones editors must not set. `--simple` puts create/edit in modals on one page, `--view` adds a read-only `ViewPage` at `{models}/{model}/view` (not with `--simple`), trashed tabs with restore and force delete come with the `SoftDeletes` trait (`--soft-deletes` without it is refused), `--policy` gates the pages through the model policy (`create` on the create page and `viewAny` on the others, since a page gate has no record; `view`/`update`/`delete` per record) and creates it when missing (a new policy denies everything until you fill it in, and the command says so); without it, anyone who can open the panel can write every row, `--tests` writes a feature test, `--group=`/`--no-nav` as for pages, `--force` overwrites. Without the table it writes TODO pages. Refuses to write anything when a target file exists, unless `--force`, or when a page already registered on a panel holds one of the generated paths or slugs. |
| `php artisan tbtop:cache-pages` | Atomically rebuilds the discovered page index for all configured panels. Run before `route:cache`; rebuild both after changing discovered pages. |
| `php artisan tbtop:media-regenerate` | Builds the conversion variants stored media lacks for the current `media.profiles`, from each original (raster images only; SVG and missing originals are skipped). `--profile=sm --profile=md` limits it to named profiles, `--force` rebuilds existing variants too (after changing a profile's size, format or fit) and deletes files the new set no longer uses. It also rewrites the item's width and height from the decoded original, so a JPEG phone photo uploaded before EXIF orientation was applied gets upright sides. Fails, after processing the rest, if any item throws. |
| `php artisan tbtop:skills` | Copies the agent skills the package ships (`resources/boost/skills/`, the folder Laravel Boost also reads) into `.agents/skills/` and lists them, one line each, in a marked block of `AGENTS.md`; text outside the block is the app's own. Rerun it after an upgrade. `--check` writes nothing and fails when a skill or the list is out of date (for CI), `--dir=` and `--agents=` move them, and `--agents=` with an empty value leaves `AGENTS.md` alone. A folder without the `.installed-by-tbtop-skills` marker is the app's own skill and is never changed. |
| `php artisan tbtop:clear-cached-pages` | Removes the discovered page index. Also run `route:clear` to return to uncached routing. |

---

## The contract gate

The PHP DSL, the JSON Schema (`packages/contracts/structure.schema.json`), and
the React zod grammar describe **one** wire vocabulary. They drift silently.

### The drift guard

`packages/contracts/fixtures/kitchen-sink.json` is the shared artifact:

1. The PHP side emits it (serializes `KitchenSinkPage`).
2. `ContractTest.php` validates the emission against the schema.
3. `ContractTest.php` diffs the emission against the committed snapshot.
4. The client renders the snapshot in its own tests.

One file, both sides pinned to it.

### When to run

After **any DSL change** (new block kind, new field kind, any shape change):

```bash
# from packages/php/
vendor/bin/pest --filter Contract
```

If the kitchen-sink output changed intentionally, regenerate the snapshot:

```bash
UPDATE_FIXTURES=1 vendor/bin/pest --filter Contract
```

Then **review the diff** — an unexpected diff means the wire shape broke.

### The parity test

`FieldKindParityTest.php` (`packages/php/tests/FieldKindParityTest.php`)
enforces that `KindClass::make('x')` and `$s->kind('x')` produce identical
serialized output for every built-in kind registered in `S::BUILT_IN_KINDS`.
Add a field kind → register it in both spots or this test fails.

### The rule

> **A new block or field kind → schema update + PHP contract test in the same
> change. Never in separate PRs.** Two separate PRs means two truths (PHP says
> one shape, client expects another) with no gate catching the gap.

### Shared formatting: table cells and display values

`Tbtop\Admin\Http\KindFormat::apply(string $kind, array $meta, mixed $value)` is the
single source of date/datetime/number/money formatting. Both the table column projection
(`ColumnProjection`) and the `displayValue` display block call it, so a value formats
identically whether it lands in a table cell or a detail view.

The **four display-value kinds** (M-96) — `displayValue`, `displayImage`,
`displayRichtext`, `displayKeyValue` — each have an `allOf` if/then branch in
`structure.schema.json` with `additionalProperties: false` on their options. The wire split
mirrors the table:

- `displayValue` with `money`/`date`/`datetime`/`number`: the formatted string is baked into
  `options.value` server-side (no format meta on the wire — it would be dead weight).
- `displayValue` with `badge`/`boolean`/`icon`: emits the raw value plus its
  color/icon meta (`badge`/`boolean`/`iconMap`); the client renders it, reusing the table
  cell helpers (`BadgeCell`/`BooleanIconCell`/`IconMapCell`) via a synthesized column slice.
- `displayRichtext` ships the Lexical `state` map; the client mounts a read-only,
  lazy-loaded `LexicalComposer` (shared `NODES`+`theme` with the editor) to render it.

For the full picture of adding a new field kind to both sides, see
[./fields.md](./fields.md).

### Navigation wire shapes

`tbtop.nav` (`$defs/nav`) and `tbtop.userMenuItems` (`$defs/userMenuItems`) are shared
Inertia props built by `NavBuilder::build($panel)` and `PanelConfig::userMenuItems()`
respectively (`packages/php/src/AdminServiceProvider.php`). Three `$defs` in
`structure.schema.json` cover them:

- **`navItem`** — `{label, href, order, icon?, badge?, badgeColor?, newTab?, section?, children?}`.
  `children` is a self-referencing array of `navItem` — the nesting mechanism for
  `nav()['parent']` (see [./recipes.md](./recipes.md#recipe-9--navigation-configuration)).
  `section` appears only on top-level items of a named group.
- **`navGroup`** — `{key, group, items: navItem[], icon?, collapsible?, collapsed?, description?, sections?}`; `nav` is
  `navGroup[]`. `group` is the display label or `null` for the single ungrouped bucket
  (items that declared no group), which the client renders without heading or indent.
  `sections` is `{key, label}[]` for the non-empty sections, in render order; the server
  already emits `items` in that order, so the client only groups adjacent items by `section`.
  `description` is the resolved `NavGroup::description()` text, absent when unset.
- **`userMenuItem`** — `{label, href, icon?, newTab?}`; no `order`/`children` — user-menu
  entries are a flat list, not grouped or nested.

All three are `additionalProperties: false`, same drift-guard discipline as every other
wire shape: `ContractTest.php` asserts a nested-nav tree and a `userMenuItems` payload
against these `$defs` directly (not via the kitchen-sink snapshot, since nav depends on
panel/page wiring the kitchen-sink fixture doesn't exercise).

The page prop `navGroup` (not a shared prop, no `$def`) carries the current page's
`nav()['group']` key, sent only when declared. The `rail-sidebar` layout uses it to pick the
active group on pages no nav item's URL covers.

---

## Client extension points

Use these when you need an app-specific field or block **without editing the
core packages**. The mechanism is the block registry in
`packages/client/src/render/blockRegistry.ts`.

### The three functions

**`registerBlock`** — lowest-level registration. Takes a full descriptor and
stores it in the registry.

```ts
// packages/client/src/render/blockRegistry.ts
function registerBlock<TKind extends string, TOptions>(
  descriptor: BlockDescriptor<TKind, TOptions>,
): BlockDescriptor<TKind, TOptions>
```

Where `BlockDescriptor` is:

```ts
interface BlockDescriptor<TKind extends string = string, TOptions = unknown> {
  kind: TKind;
  behavior: "leaf" | "container" | "field";
  render: ComponentType<RenderProps<TOptions>>;
  defaultOptions?: Partial<TOptions>;
}
```

**`defineBlock`** — thin wrapper over `registerBlock`; takes `kind` and the
descriptor body separately.

```ts
// packages/client/src/render/defineBlock.ts
function defineBlock<TKind extends string, TOptions>(
  kind: TKind,
  descriptor: {
    behavior: "leaf" | "container" | "field";
    render: ComponentType<RenderProps<TOptions>>;
    defaultOptions?: Partial<TOptions>;
  },
): BlockDescriptor<TKind, TOptions>
```

**`defineFieldClient`** — higher-level helper for field kinds. Accepts separate
`form` and `cell` components, and wires the surface-switching logic
automatically.

```ts
// packages/client/src/render/defineFieldClient.tsx
interface FieldClientDescriptor<P = unknown> {
  form: ComponentType<FieldFormProps<P>>;
  cell: ComponentType<FieldCellProps<P>>;
  defaultOptions?: P;
}

function defineFieldClient<T extends string, P>(
  type: T,
  descriptor: FieldClientDescriptor<P>,
): BlockDescriptor<T, P>
```

### Canonical example: rating field in the demo consumer

The demo registers a custom `rating` field on **both** sides. This is the
pattern to follow in a consumer project.

Client (`apps/demo/resources/js/admin.tsx`) — `defineFieldClient` takes a
separate `form` and `cell` component, so you don't branch on `ctx.surface`
yourself:

```tsx
defineFieldClient<"rating", number>("rating", { form: RatingForm, cell: RatingCell });
```

PHP (`apps/demo/app/Admin/Fields/Rating.php`) — a `Field` subclass whose
`kind()` returns the same wire string, with fluent setters for its options:

```php
final class Rating extends Field
{
    protected function kind(): string
    {
        return 'rating';
    }

    public function max(int $max): static
    {
        return $this->set('max', $max);
    }
}
```

Registered in the consumer's service provider
(`apps/demo/app/Providers/AppServiceProvider.php`), which is what makes
`$s->rating('score')` resolve:

```php
S::register('rating', Rating::class);
```

Call `registerBlock` (or `defineBlock` / `defineFieldClient`) **before**
`createInertiaApp` in your admin entry file. The block registry must be
populated before the first render.

### Cross-wire note

Registering only on the client gives you a **client-only** field: the React
side can render the kind, but no PHP builder emits it. That is fine for fields
whose options originate client-side (hardcoded or from a non-DSL source).

To compose the field in the PHP DSL (e.g. `$s->rating('score')`) you need the
PHP half too — a `Field` subclass plus `S::register()`, as shown above. The
demo's `rating` has both, which is why it works end to end.

Two things you do **not** need for a consumer-app field like this:

- **No schema entry.** `packages/contracts/structure.schema.json` takes an open
  kind string; only structurally distinct kinds need a schema branch.
- **No core registry edit.** `S::register()` is the two-phase escape hatch —
  `S::BUILT_IN_KINDS` and `kindMap()` are for kinds shipped *by the package*.
  A consumer field never touches `packages/php/src/Dsl/S.php`.

See [./fields.md](./fields.md) for the full new-field checklist.
