//! The `@tbtop/inertia-admin` client bundle: Vite's dev server or the built manifest.

use std::path::PathBuf;

use laravel::http::{Request, Response};
use tbtop_admin::prelude::serve_vite_asset;
use tbtop_admin::server::{vite_dev_tags, vite_manifest_tags};

const ENTRY: &str = "src/client.tsx";

/// The `<head>` tags loading the client: `VITE_DEV_SERVER` when set, else `public/build`.
pub fn head() -> String {
    if let Ok(dev_server) = std::env::var("VITE_DEV_SERVER")
        && !dev_server.trim().is_empty()
    {
        return vite_dev_tags(&dev_server, ENTRY);
    }
    let manifest = build_dir().join(".vite/manifest.json");
    match vite_manifest_tags(&manifest, ENTRY, "/build/") {
        Ok(tags) => tags,
        // No build yet: expect `bun run dev:client` on its default port.
        Err(_) => vite_dev_tags("http://localhost:5174", ENTRY),
    }
}

/// `GET /build/{*path}`: the built client assets.
pub async fn build_asset(request: Request) -> Response {
    serve_vite_asset(build_dir(), "/build/", &request).await
}

fn build_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("public/build")
}
