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

Then open `http://127.0.0.1:8000/admin` (Dashboard) or `http://127.0.0.1:8000/admin/posts` (Posts) in your browser, or inspect the Inertia / JSON endpoints directly:

```bash
curl -H 'X-Inertia: true' http://127.0.0.1:8000/admin/posts
curl http://127.0.0.1:8000/admin/posts/tables/posts
```

## What it demonstrates

- Explicit registration via `Application::configure().with_providers(|p| p.add(TabletopServiceProvider::new(admin)))`
- Real `@tbtop/inertia-admin` React + Inertia v3 frontend compiled with Vite (`vite_manifest_tags` / `vite_dev_tags`)
- Rust-idiomatic per-field validation (`Rule::Required`, `Rule::Min`, `Rule::Max`, `Rule::In`, `Rule::Regex`, `Rule::Integer`)
- Dynamic tables backed by `QueryDriver` (`InMemoryDriver`) with search, filters, tabs, summaries, inline edits, drag-reorder, bulk actions, and CSV export
- Dashboard KPI stats, Recharts charts, live regions, and notifications
