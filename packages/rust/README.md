# `tbtop-admin` — Tabletop Admin for Laravel for Rust

Contract-first Rust DSL and Laravel for Rust (`laravel-rust`) server runtime for **Tabletop Admin**, rendered by `@tbtop/inertia-admin` over Inertia.

**Website: [tbtop.dev/rust](https://tbtop.dev/rust)**

> **1.0 release candidate.** The DSL and the client contract are frozen: only fixes go in until
> 1.0.0. Coming from 0.x, see
> [UPGRADE.md](https://github.com/DiVotek/tbtop/blob/main/UPGRADE.md). The
> [demo app](https://github.com/DiVotek/tbtop/tree/main/apps/rust-demo) shows every feature.

> Part of [Tabletop](https://github.com/DiVotek/tbtop): the same admin DSL and React client in
> [PHP](https://github.com/DiVotek/tbtop/tree/main/packages/php),
> [Go](https://github.com/DiVotek/tbtop/tree/main/packages/go),
> Rust and [Node.js](https://github.com/DiVotek/tbtop/tree/main/packages/node).

## Highlights

- **100% wire-contract parity** with `packages/contracts/structure.schema.json` and `packages/contracts/fixtures/kitchen-sink.json` (verified byte-for-byte including key order).
- **All 26 wire field kinds** (`text`, `textarea`, `password`, `otp`, `number`, `date`, `datetime`, `time`, `daterange`, `boolean`, `checkbox`, `checkboxlist`, `radio`, `togglebuttons`, `slider`, `select`, `tags`, `colorpicker`, `keyvalue`, `slug`, `upload`, `media`, `relation`, `repeater`, `richtext`, `in`).
- **Rust-idiomatic per-field validation** via typed `Rule::*` variants (plus raw Laravel rule strings) that emit client `constraints` and enforce server-side `422` validation (including `repeater.*` wildcards).
- **Explicit Laravel for Rust registration** via `TabletopServiceProvider` and `.with_providers(...)`, keeping auth guards owned by the host application.
- **Dynamic `QueryDriver` abstraction** for tables (filtering, search, per-column search, tabs, summaries, sorting, pagination, inline edits, drag-reorder, and CSV export), with `SqlDriver` (Laravel for Rust database layer, `database-*` features) and `InMemoryDriver` built in.

## Install into a Laravel for Rust app

`tbtop-admin install` sets up a fresh `laravel new --rust` app: the dependency (with the
database backend `laravel-rust` uses), `src/admin` (the panel, a dashboard, `LoginPage` and a
profile page), an `admin:user` command and the service provider in `src/app.rs`. It runs
before the app has a panel, so it is a standalone binary:

```bash
# cargo skips a release candidate unless you name its version
cargo install tbtop-admin --version 1.0.0-rc.1 --features cli   # or: --path packages/rust from a checkout
tbtop-admin install [--prefix /admin] [--media] [--path DIR] [--force]
cargo run -- migrate
cargo run -- admin:user                           # prompts for name, email and password
cargo run -- serve                                # then open /admin
```

Files that exist are kept unless `--force`; patches it already made are skipped, so a second run
changes nothing. The panel serves the prebuilt client embedded in the crate
(`PanelClient::Embedded`, at `/vendor/tbtop-admin/`), so the app needs no Vite build for it;
`PanelConfig::host_client()` switches a panel to the host's own build of `@tbtop/inertia-admin`
(`head_html` then carries its Vite tags). The skeleton runs its `HandleInertiaRequests` on the
`web` group: install adds `.without_middleware::<HandleInertiaRequests>()` to the provider, because
a second Inertia layer on a panel request takes the flashed validation errors before the panel's.

### Resource pages from a table

```bash
cargo run -- make:tbtop-resource Article [--table articles] [--group Content] [--no-nav] [--force]
```

Writes `src/admin/articles.rs` with a list (search, sort, row and bulk delete), a create and an
edit page over the table, and adds them to `pages()` in `src/admin/mod.rs`. Fields follow the
columns the database reports (run the migration first): strings, text, numbers, decimals,
booleans, dates, date-times and times get their fields; `NOT NULL` is `required`, a unique index
is a `unique:` rule that ignores the edited row, a foreign key is a searchable relation picker over
the referenced table (labelled by its `name`, `title`, `label` or `email`) with an `exists:` rule,
and `slug` fills from `title`/`name`. Timestamps, `password`, `remember_token` and JSON columns
get no field. A table with `deleted_at` hides trashed rows and deleting moves rows to the trash.
Without the table, the fields come from the model's struct in `src/models`. The pages write
through `SqlDriver::insert`, `update`, `trash`, `delete` and `find`, which bind each value as its
column's type on SQLite, PostgreSQL and MySQL; the generated file is the app's to change.

### Agent skills

```bash
cargo run -- tbtop:skills [--check] [--dir .agents/skills] [--agents AGENTS.md]
```

Writes the crate's agent skill (a short map of where each part of the DSL lives in the crate
source, for the version the app builds against) into `.agents/skills/tbtop-admin` and lists it in
a managed block of `AGENTS.md`. Rerun it after an upgrade; `--check` fails when the copy is out of
date, for CI. Text outside the block and skills folders the command did not write are left alone;
`--agents ""` skips the agents file.

## Usage

```rust
use std::process::ExitCode;

use laravel::prelude::*;
use tbtop_admin::{PanelConfig, TabletopAdmin, TabletopServiceProvider};

fn main() -> ExitCode {
    let admin = TabletopAdmin::new(PanelConfig::new("admin", "/admin").brand_name("My Admin"));

    Application::configure()
        .with_providers(move |providers| {
            providers.add(TabletopServiceProvider::new(admin));
        })
        .run()
}
```

### Callbacks

Every server hook takes one async closure returning `Result<_, AdminError>`; synchronous code
is written as `async move { ...; Ok(..) }`. Handler data deserializes into the type the closure
names, raw JSON when it names none (`|ctx: FormSubmitCtx|`):

```rust
#[derive(Deserialize)]
struct PostInput { title: String, views: u32 }

s.form("post", fields)
    .on_submit(|ctx: FormSubmitCtx<PostInput>| async move {
        // ctx.data: PostInput, from the validated declared keys; a mismatch answers 422 on its field
        Ok(Effects::new().notify(format!("Saved {}", ctx.data.title)))
    });
s.action("publish").on_row(|ctx: RowCtx<PostRow>| async move { Ok(Effects::new()) });
s.action("purge").on_selection(|ctx: SelectionCtx<i64>| async move { Ok(Effects::new()) });
Column::new("published").toggle().on_save(|ctx: InlineSaveCtx<bool>| async move { Ok(None) });
```

`Page::nav_badge` is async too and gets the request's `RenderContext`, so a page can count
rows for its navigation badge; badges are awaited concurrently, and a failing one is logged
and left out:

```rust
async fn nav_badge(&self, _ctx: &RenderContext) -> Result<Option<NavBadge>, AdminError> {
    let drafts = Post::query().filter(Post::status.eq(PostStatus::Draft)).count().await?;
    Ok((drafts > 0).then(|| NavBadge::new(drafts).color(Color::Warning)))
}
```

### Table cells

Rows reach the browser projected, as in PHP: only the visible columns, the key (also `_key`),
the group column, `_recordUrl`, `_tooltips` and `_descriptions`. `link(..)` replaces the cell's
value; `format_using(|value, row| ..)` or the kind formats it on the server: `date("d.m.Y")`,
`datetime(..)`, `time(..)` take PHP date formats, `decimals(2)` and `money("USD")` follow
`number_format`. `hidden()` / `visible(bool)` keep a column off the wire, the rows, search,
export and inline edits. Export writes the cells the table shows.

`select` / `relation` options come from a database query (feature `database`), as in PHP: the
closure returns an unexecuted model or table query; the endpoint adds the `contains` search on
`label_key` (default `name`), orders by it, caps it at `search_limit` (default 50), and resolves
saved values by `value_key` (default `id`) through the same query.

```rust
s.relation("country_id")
    .query(|_deps| Country::query().filter(col("active").eq(true)))
    .label_key("name")
    .searchable();
```

`options_using(|search, deps| async move { Ok(options) })` (+ `on_load`) serves options from
anything else.

### Backends, auth, security

- `TabletopAdmin::new` starts with **no** data backends: add `.driver(..)`, `.notifications(..)`,
  `.disk(..)`, `.media(..)`. `.disk(Arc::new(StorageDisk::public()))` stores uploads on Laravel for
  Rust's `public` disk (served at `/storage`). `.media(Arc::new(SqlMediaLibrary::new()))` (feature
  `database`) keeps the media library in PHP's `tbtop_media` tables, with its files on that disk;
  the provider adds their migrations only for a panel on it. Uploads follow PHP's `MimePolicy`:
  HTML and the XML family other than SVG are refused, an SVG is stored only after
  `DefaultSvgSanitizer` strips its active content (PHP's `SvgSanitizer`; upload fields too,
  `TabletopAdmin::svg_sanitizer(..)` replaces it), other types must match
  `PanelConfig::media_accept` (PHP's default list), and the stored extension comes from the
  type, not the client's file name. A file over `PanelConfig::media_max_size` (10 MiB) is a
  `422`. `POST {prefix}/api/media/import-url` downloads the file under PHP's `UrlFetcher` guards:
  public addresses only with the connection pinned to the checked one, no redirects,
  `media_import_hosts` (`fnmatch`, empty = any public host), `media_import_timeout` and the size
  and type checks above. The import connects directly (`HTTP(S)_PROXY` is ignored: a proxy would
  resolve the host again and undo the pinning), so a server without direct egress cannot import.
  A raster image gets PHP's resized variants in `sizes` (`thumb` 320x320, `sm` 640, `md` 1024,
  `lg` 1600, WebP; `SqlMediaLibrary::profiles(..)` replaces them, WebP is lossless here).
  After adding or changing a profile, `tbtop:media-regenerate [--profile=NAME]... [--force]`
  (registered by the provider) builds the variants stored images lack, as in PHP.
  `s.richtext(..).images()` lets the editor insert pictures from the panel's media library.
  Replacing or deleting an item deletes its old files (after the row changes, so a failed
  file delete leaves a stray file, never a row without its file); a row's URL and files come from the disk
  its `disk` column names (`SqlMediaLibrary::read_disk(..)` adds one). A folder with items or
  subfolders is not deleted (`409`), as in PHP. Every `MediaLibrary` method returns
  `Result<_, AdminError>`, so a failing database or disk is a `500`, never an empty answer.
  `TabletopAdmin::in_memory(..)` wires in-memory ones for tests and prototypes only.
- The host owns auth. Register Laravel for Rust's session guard
  (`with_auth(|auth, _| auth.session::<Users>())`) and hand its user type to the provider:
  `TabletopServiceProvider::new(admin).auth(|u: &User| AuthUser::new(u.id.to_string(), &u.name, &u.email))`.
  `LoginPage` and `POST {prefix}/logout` sign in/out through that guard. `LoginPage` throttles
  failed sign-ins per email + client network (5 a minute; `max_attempts(n)` can only lower it,
  since laravel-rust's own `validate` caps sign-ins at 5) in the cache store, as in PHP:
  use a shared store (database, Redis) in production, and behind a reverse proxy configure
  `trust_proxies`, or every client shares the proxy's IP (and one lockout per email).
- Panel routes run in the `web` group: session, encrypted cookies and CSRF
  (`PreventRequestForgery`; the client sends `X-XSRF-TOKEN`). Flash (effects + errors) lives
  in the session. Private upload previews are temporary signed URLs (HMAC-SHA256 with
  `APP_KEY`, 5 minutes, bound to panel/page/field/path).

### Database tables: `SqlDriver`

`SqlDriver` serves tables from Laravel for Rust's database layer (`db::table`), the way the PHP
package uses Eloquent: no host-written driver. Enable a backend feature (it forwards to
`laravel-rust`'s and reuses its `sqlx`):

```toml
tbtop-admin = { version = "0.9", features = ["database-sqlite"] } # or database-postgres / database-mysql
```

```rust
use tbtop_admin::server::SqlDriver;

// One driver for the panel: the app's default connection, resolved per query.
let admin = TabletopAdmin::new(panel).driver(Arc::new(SqlDriver::new()));

// In a page: the table names its model, checked by the compiler.
s.table_for::<Post>()                         // table "posts": Post's table, key, connection, columns
    .scope(Post::deleted_at.is_null())        // soft deletes
    .columns([/* … */]);
s.table("drafts")                             // any name, any source
    .source(TableSource::named("posts").columns(["id", "title", "status"]));
```

- Every driver call carries the table's `TableSource`: `s.table("leads")` reads the source
  `leads` (its table name), `s.table_for::<M>()` / `TableSource::model::<M>()` read `M::META`'s
  table, key, connection and columns. `TableSource::key(..)`, `.connection(..)`, `.columns(..)`
  override them. `SqlDriver::connection("reporting")` or `SqlDriver::on(handle)` pick the default
  connection; `.key_name("uuid")` changes the default key.
- A table can bring its own driver: `.driver(Arc::new(cms_driver))` serves that table (listing,
  counts, summaries, inline edits and their `unique`/`exists` rules, reorder, export) while the
  others use the panel's.
- Filters (`=`, `in` with `null`, `contains`, `>=`, `<=`), search (OR of `LIKE` over the search
  fields), sorting, `limit`/`offset` pagination, `COUNT(*)` and `SUM`/`AVG`/`MIN`/`MAX` summaries run
  in SQL. Reorder writes all positions in one transaction. `unique`/`exists` rules query it through
  `Validator::driver(&driver)`.
- `TableSource::scope(condition)` (or `TableBuilder::scope`) limits a source to matching rows for
  every query and write, the way a PHP table's `query(fn () => Post::query())` carries model
  scopes. `InMemoryDriver` ignores scopes.
- Column names are checked before any SQL is built: each must be a plain identifier and one of the
  table's real columns (read once from the schema and cached; `forget_schemas()` after a runtime
  migration), and one of the source's declared columns when it declares them. Anything else fails
  with `DriverError::Unsupported`. Values bind as their column's type (`"20"` against an integer
  column binds `20`), so PostgreSQL's strict comparisons work with query-string input.
- A table query selects only what the table reads (`TableQuery::select`): its key, visible
  columns, group column and the fields its closures declare with `Column::uses` /
  `TableBuilder::uses` (e.g. `.link(|r| …r["slug"]…, false, None).uses(["slug"])`). A column no
  table shows, such as a password hash, never leaves the database; responses also carry only the
  projected columns.
- A `<=` day bound (`2024-01-31`) on a date-time column compares by date, like `whereDate`, so the
  whole end day is kept. Rows order by the key after the requested sort, so pages are stable.

### Languages

`PanelConfig::locales` are the panel's UI languages; the crate ships `en` and `uk` (its own
words in `lang/uk.json`, the client's in `tbtop.messages`). Every panel request runs in the
language the user picked (`lang::set_locale`), so `lang::get!` in your pages, validation and the
mails a request sends follow it. Write labels, titles and option labels in English and translate
them in the app's `lang/uk.json`; the app's translation wins over the crate's. Validation
messages read the same files, which `laravel lang:publish uk` fills with Laravel's templates.

See `apps/rust-demo` for a complete runnable Laravel for Rust application with Dashboard and Posts CRUD pages.

## MCP

`.mcp(McpConfig)` serves the panel to AI agents at `POST /api/{prefix}/mcp` (the app's `api`
group: no session, no CSRF), stateless streamable HTTP with JSON-RPC 2.0 batches. The three
tools are the PHP, Node and Go servers': `search` (pages, their executables with fields and
rules, their tables; `values: true` for a form's current data), `query` (table rows with
search, filters, sort, paging; or a field's dynamic options) and `execute` (an action or a
form, id `page:name`).

```rust
let admin = TabletopAdmin::new(config).mcp(
    McpConfig::new(|request: McpRequest| async move {
        // The token is the host's: look up the user it belongs to, or `None` for a 401.
        Ok(tokens::user_for(request.bearer_token()).await?)
    })
    .allowed_origins(["https://admin.example.com"])
    .read_only(|request, _user| tokens::is_read_only(request.bearer_token()))
    .fetch_remote(PublicOnlyFetch::new()),
);
```

- The agent acts as the user `authenticate` returns: the panel's gate, every page's `can_view`,
  every action's `authorize()` and every validation rule run as for that user. Public pages and
  pages whose `Page::mcp()` is `false` are never listed; `.mcp(false)` hides an action.
- A request with an `Origin` outside `allowed_origins` gets `403` (DNS rebinding); without
  `Origin` (a desktop agent, a CLI) it goes on to authentication.
- A `read_only` caller sees and may run only `search`, `query` and host tools marked
  `McpTool::read_only()`.
- Upload fields take `{"url": "https://…"}` once `fetch_remote` is set: `PublicOnlyFetch`
  refuses private, loopback, link-local and reserved addresses, pins the checked address, follows
  no redirect and stops past the field's `max_size`; the file is then checked against the
  field's `accept` and stored as the upload endpoint would. Media fields stay excluded.
- `McpConfig::tool(McpTool::new(name, description, |call| async { … }))` adds host tools;
  `no_panel_tools()` serves only those.

## Testing

```bash
cd packages/rust
cargo test
```
