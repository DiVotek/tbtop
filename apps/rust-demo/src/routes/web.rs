use laravel::prelude::*;

use crate::admin;

pub fn routes(route: &mut Router) {
    route.get("/", || async { Redirect::to("/admin") });
    // The client bundle `bun run build` writes to `public/build`.
    route.get("/build/{*path}", admin::vite::build_asset);
}
