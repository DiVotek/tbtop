# Tabletop Admin — Laravel for Rust Demo

Reference consumer application demonstrating `tbtop-admin` (`packages/rust`) wired into a **Laravel for Rust** (`laravel-rust`) application with explicit `ServiceProvider` registration.

## Quick start

```bash
cd apps/rust-demo
cargo run -- serve
```

Then visit `http://127.0.0.1:8000/admin` or request the Inertia payload directly:

```bash
curl -H 'X-Inertia: true' http://127.0.0.1:8000/admin/posts
curl http://127.0.0.1:8000/admin/posts/table/posts
```

## What it demonstrates

- Explicit registration via `Application::configure().with_providers(|p| p.add(TabletopServiceProvider::new(admin)))`
- Rust-idiomatic per-field validation (`Rule::Required`, `Rule::Min`, `Rule::Max`, `Rule::In`, `Rule::Regex`, `Rule::Integer`)
- Dynamic tables backed by `QueryDriver` (`InMemoryDriver`) with search, filters, tabs, summaries, inline edits, drag-reorder, bulk actions, and CSV export
- Dashboard KPI stats, charts, live regions, and notifications
