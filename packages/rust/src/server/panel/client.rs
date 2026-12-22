//! The prebuilt admin client this crate embeds: the build of `packages/client/standalone`
//! (the same bundle the Go module embeds), served at `/vendor/tbtop-admin/` through Laravel
//! for Rust's package assets. A panel on it needs no Vite build of the host's.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use serde::Deserialize;

/// The asset namespace: the bundle is served at `/vendor/tbtop-admin/<path>`.
pub(crate) const NAMESPACE: &str = "tbtop-admin";

/// The bundle's entry in its Vite manifest.
const ENTRY: &str = "app.tsx";

const MANIFEST: &str = include_str!("../../../client/bundle/.vite/manifest.json");
const IMPORT_MAP: &str = include_str!("../../../client/bundle/importmap.json");

/// Which client renders a panel's pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PanelClient {
    /// The prebuilt client embedded in this crate (the default): the panel's root view loads
    /// it from `/vendor/tbtop-admin/`, and the host needs no Vite entry for the panel.
    #[default]
    Embedded,
    /// The host's own build of `@tbtop/inertia-admin`: the panel adds no script tags, so the
    /// host puts its Vite tags in [`PanelConfig::head_html`](super::PanelConfig::head_html)
    /// and serves its build (how `apps/rust-demo` develops the client with hot reload).
    Host,
}

/// The embedded bundle's files, for [`laravel::routing::Routing::assets`]. `embed!` skips
/// dot files, so the Vite manifest is read from [`MANIFEST`] instead.
pub(crate) fn bundle() -> laravel::embed::Embedded {
    laravel::embed!("client/bundle")
}

#[derive(Deserialize)]
struct Chunk {
    #[serde(default)]
    file: String,
    #[serde(default)]
    css: Vec<String>,
    #[serde(default)]
    imports: Vec<String>,
}

#[derive(Deserialize)]
struct ImportMap {
    imports: HashMap<String, String>,
}

/// The entry script, its stylesheets and the chunks it imports statically, in load order.
struct Files {
    script: String,
    styles: Vec<String>,
    preloads: Vec<String>,
    import_map: Vec<(String, String)>,
}

static FILES: LazyLock<Files> = LazyLock::new(|| {
    let manifest: HashMap<String, Chunk> =
        serde_json::from_str(MANIFEST).expect("the embedded client's Vite manifest is JSON");
    let entry = manifest
        .get(ENTRY)
        .expect("the embedded client's manifest has its entry");
    let mut files = Files {
        script: entry.file.clone(),
        styles: Vec::new(),
        preloads: Vec::new(),
        import_map: Vec::new(),
    };
    walk(&manifest, ENTRY, &mut HashSet::new(), &mut files);
    let map: ImportMap =
        serde_json::from_str(IMPORT_MAP).expect("the embedded client's importmap.json is JSON");
    let mut imports: Vec<_> = map.imports.into_iter().collect();
    imports.sort();
    files.import_map = imports;
    files
});

fn walk(manifest: &HashMap<String, Chunk>, key: &str, seen: &mut HashSet<String>, out: &mut Files) {
    if !seen.insert(key.to_owned()) {
        return;
    }
    let Some(chunk) = manifest.get(key) else {
        return;
    };
    for imported in &chunk.imports {
        if let Some(file) = manifest.get(imported).map(|c| &c.file)
            && !file.is_empty()
            && seen.insert(format!("js:{file}"))
        {
            out.preloads.push(file.clone());
        }
        walk(manifest, imported, seen, out);
    }
    for file in &chunk.css {
        if seen.insert(format!("css:{file}")) {
            out.styles.push(file.clone());
        }
    }
}

/// The `<head>` tags that load the embedded client: the import map of the modules plugins
/// share, the stylesheets, module preloads and the entry script. `url` turns a bundle path
/// into its URL (`laravel::url::vendor_asset` in a request).
pub(crate) fn head_tags(url: impl Fn(&str) -> String) -> String {
    let files = &*FILES;
    let imports: serde_json::Map<String, serde_json::Value> = files
        .import_map
        .iter()
        .map(|(name, path)| (name.clone(), serde_json::Value::String(url(path))))
        .collect();
    // `</` can't end the script early: JSON escapes it as `<\/`.
    let map = serde_json::json!({ "imports": imports })
        .to_string()
        .replace("</", "<\\/");
    let mut tags = format!("<script type=\"importmap\">{map}</script>");
    for file in &files.styles {
        tags.push_str(&format!("<link rel=\"stylesheet\" href=\"{}\">", url(file)));
    }
    for file in &files.preloads {
        tags.push_str(&format!(
            "<link rel=\"modulepreload\" href=\"{}\">",
            url(file)
        ));
    }
    tags.push_str(&format!(
        "<script type=\"module\" src=\"{}\"></script>",
        url(&files.script)
    ));
    tags
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_bundle_has_its_entry_and_shared_modules() {
        let tags = head_tags(|path| format!("/vendor/tbtop-admin/{path}"));
        assert!(tags.starts_with("<script type=\"importmap\">"), "{tags}");
        for module in [
            "react",
            "react-dom/client",
            "@inertiajs/react",
            "@tbtop/inertia-admin",
        ] {
            assert!(
                tags.contains(&format!("\"{module}\":\"/vendor/tbtop-admin/assets/")),
                "{module}: {tags}"
            );
        }
        assert!(tags.contains("<link rel=\"stylesheet\" href=\"/vendor/tbtop-admin/assets/app-"));
        assert!(tags.ends_with(".js\"></script>"));
        let bundle = bundle();
        let script = &FILES.script;
        assert!(bundle.get(script).is_some(), "{script} is not embedded");
        for (_, path) in &FILES.import_map {
            assert!(bundle.get(path).is_some(), "{path} is not embedded");
        }
    }
}
