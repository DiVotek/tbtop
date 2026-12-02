# `tbtop-admin` — Tabletop Admin for Laravel for Rust

Contract-first Rust DSL and Laravel for Rust (`laravel-rust`) server runtime for **Tabletop Admin**, rendered by `@tbtop/inertia-admin` over Inertia.

## Highlights

- **100% wire-contract parity** with `packages/contracts/structure.schema.json` and `packages/contracts/fixtures/kitchen-sink.json` (verified byte-for-byte including key order).
- **All 26 wire field kinds** (`text`, `textarea`, `password`, `otp`, `number`, `date`, `datetime`, `time`, `daterange`, `boolean`, `checkbox`, `checkboxlist`, `radio`, `togglebuttons`, `slider`, `select`, `tags`, `colorpicker`, `keyvalue`, `slug`, `upload`, `media`, `relation`, `repeater`, `richtext`, `in`).
- **Rust-idiomatic per-field validation** via typed `Rule::*` variants (plus raw Laravel rule strings) that emit client `constraints` and enforce server-side `422` validation (including `repeater.*` wildcards).
- **Explicit Laravel for Rust registration** via `TabletopServiceProvider` and `.with_providers(...)`, keeping auth guards owned by the host application.
- **Dynamic `QueryDriver` abstraction** for tables (filtering, search, per-column search, tabs, summaries, sorting, pagination, inline edits, drag-reorder, and CSV export), with `InMemoryDriver` built in.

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

### Backends, auth, security

- `TabletopAdmin::new` starts with **no** data backends: add `.driver(..)`, `.notifications(..)`,
  `.disk(..)`, `.media(..)`. `TabletopAdmin::in_memory(..)` wires in-memory ones for tests and
  prototypes only.
- The host owns auth. Register Laravel for Rust's session guard
  (`with_auth(|auth, _| auth.session::<Users>())`) and hand its user type to the provider:
  `TabletopServiceProvider::new(admin).auth(|u: &User| AuthUser::new(u.id.to_string(), &u.name, &u.email))`.
  `LoginPage` and `POST {prefix}/logout` sign in/out through that guard.
- Panel routes run in the `web` group: session, encrypted cookies and CSRF
  (`PreventRequestForgery`; the client sends `X-XSRF-TOKEN`). Flash (effects + errors) lives
  in the session. Private upload previews are temporary signed URLs (HMAC-SHA256 with
  `APP_KEY`, 5 minutes, bound to panel/page/field/path).

See `apps/rust-demo` for a complete runnable Laravel for Rust application with Dashboard and Posts CRUD pages.

## Testing

```bash
cd packages/rust
cargo test
```
