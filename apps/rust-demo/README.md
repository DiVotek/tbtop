# Tabletop Admin — Laravel for Rust Demo

Reference consumer application demonstrating `tbtop-admin` (`packages/rust`) wired into a **Laravel for Rust** (`laravel-rust`) application with explicit `ServiceProvider` registration and the real `@tbtop/inertia-admin` React client via Vite.

## Quick start

```bash
# 1. Build the @tbtop/inertia-admin client bundle (once, or run `bun run dev:client` with VITE_DEV_SERVER)
cd apps/rust-demo
bun install
bun run build

# 2. Boot the Laravel for Rust server (APP_KEY is required by laravel-rust)
APP_KEY="base64:$(openssl rand -base64 32)" \
APP_URL="http://127.0.0.1:8000" \
cargo run -- serve --host 127.0.0.1 --port 8000
```

Then open `http://127.0.0.1:8000/admin` in your browser. On first boot the app automatically migrates and seeds an SQLite database at `database/demo.sqlite` (override with `TBTOP_DEMO_DB=/path/to/demo.sqlite`).

### Routes

- `/admin` — Dashboard (KPI stats, views chart, recent posts)
- `/admin/posts` — Posts index table (tabs, filters, per-column search, summaries, inline toggle, drag-reorder, quick create slide-over, row & bulk actions, CSV export)
- `/admin/posts/new` — Full create post form (Lexical rich text with Callout embed, creatable Author select, repeatable sections, live preview)
- `/admin/posts/{post}/edit` — Edit post page with Unpublish & Delete actions
- `/admin/posts/{post}` — Read-only article detail page

## What it demonstrates

- Explicit registration via `Application::configure().with_providers(|p| p.add(TabletopServiceProvider::new(admin)))`
- Real `@tbtop/inertia-admin` React + Inertia v3 frontend compiled with Vite (`vite_manifest_tags` / `vite_dev_tags`)
- Panel appearance presets (`vega`, `max_content_width("7xl")`) and environment indicator (`Rust Demo`)
- Rust-idiomatic per-field validation (`Rule::Required`, `Rule::Min`, `Rule::Max`, `Rule::In`, `Rule::Regex`, `Rule::Integer`)
- SQLite-backed `QueryDriver` (`BlogStore` via `rusqlite`) with full blog CRUD, search, filters, tabs, summaries, inline edits, drag-reorder, bulk actions, and CSV export
