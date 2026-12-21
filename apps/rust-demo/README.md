# Tabletop Admin — Laravel for Rust demo

The reference [Laravel for Rust](https://crates.io/crates/laravel-rust) application for
`tbtop-admin` (`packages/rust`), built the way `apps/demo` is built on Laravel: models and
migrations, seeders, a session guard with hashed passwords, and the admin pages written in
the Rust DSL, rendered by the real `@tbtop/inertia-admin` React client through Vite.

## Run it

```bash
cd apps/rust-demo

# 1. The client bundle (once; see "Client hot reload" for the dev server)
bun install
bun run build

# 2. .env from .env.example, with a fresh APP_KEY
cargo run -- key:generate

# 3. The SQLite database (database/database.sqlite): migrate, then seed
cargo run -- migrate
cargo run -- db:seed
# or both from scratch: cargo run -- migrate:fresh --seed

# 4. Serve
cargo run                                   # http://127.0.0.1:8000
# cargo run -- serve --host 127.0.0.1 --port 8000
```

Open <http://127.0.0.1:8000/admin> and sign in as **admin@admin.com / password**.

`cargo run -- list` shows every console command.

### Client hot reload

```bash
bun run dev:client                                      # Vite on :5174
VITE_DEV_SERVER=http://localhost:5174 cargo run         # pages load the client from Vite
```

Without `VITE_DEV_SERVER` the pages load `public/build`.

### Tests

```bash
cargo test
```

`tests/smoke.rs` boots the application on an in-memory SQLite database
(`src/testing.rs`), runs the migrations and the seeders, signs in through the login form,
opens every page, reads the posts and users tables, submits the post form, and calls the
dependent-option, create-option and live-region endpoints.

## Layout

| Path | What it holds |
| --- | --- |
| `src/app.rs` | `configure()`: migrations, the session guard over `User`, the `TabletopServiceProvider` and the route files |
| `src/routes/web.rs` | `/` (redirects to `/admin`) and the built client assets under `/build` |
| `src/models/` | `User`, `Post`, `Brand`, `Country`, `City`, `Setting` (`#[model]`, `#[belongs_to]`, `#[has_many]`) |
| `database/migrations/` | One file per change, as `apps/demo/database/migrations` |
| `database/seeders/` | The admin user, posts, brands, countries → cities → people, the settings row |
| `src/admin/mod.rs` | The panel: appearance, one `SqlDriver` for every table (each page names its model with `s.table_for::<Post>()`), the `public` storage disk |
| `src/admin/pages/` | The pages (below) |
| `src/testing.rs` | The test application: `sqlite::memory:`, fast hashing, in-memory session and cache |
| `src/client.tsx` | The client entry: `@tbtop/inertia-admin` from `packages/client/src` |

## Pages

| URL | As in `apps/demo` | Shows |
| --- | --- | --- |
| `/admin` | `DashboardPage` | Stats with a parameter, the latest posts (polling), a notification, bar and donut charts, display blocks |
| `/admin/posts` | `PostsIndexPage` | Search, per-column search, modal filters, tabs with counts, summaries, CSV/XLSX export, quick create, row and bulk actions, drag-reorder, inline publish toggle, soft delete; a users table |
| `/admin/posts/new`, `/admin/posts/{post}/edit` | `PostCreatePage`, `PostEditPage` | The post form: Lexical body with an embed, a creatable author relation, a repeater; saved through `Post` with a typed `PostInput` |
| `/admin/posts/{post}` | `RecordDetailPage` | A read-only post |
| `/admin/brands` | `BrandsIndexPage` | A model table |
| `/admin/relation-demo` | `RelationDemoPage` | A relation over a query, a select over a static list, a multiple select |
| `/admin/dependent-fields-demo` | `DependentFieldsDemoPage` | Country → City → User; countries and cities created from the picker |
| `/admin/live-region-demo` | `LiveRegionDemoPage` | A card rendered from the database whenever the picked user changes |
| `/admin/upload-demo` | `UploadDemoPage` | Upload fields on the `public` disk (`storage/app/public`) |
| `/admin/settings` | `SettingsPage` | The settings row |
| `/admin/login`, `/admin/profile` | auth pages | Sign-in, profile and password change through the session guard |

Not ported: API tokens, the media library pages and picker (the package has the media
library, `SqlMediaLibrary`; this demo does not wire one), the soft-delete trash page, two-factor sign-in, and the PHP-only showcase pages
(playground, validation rules, new features, login preview, post documents, nested settings).
