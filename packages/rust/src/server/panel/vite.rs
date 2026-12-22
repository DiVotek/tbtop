//! The `<script>`/`<link>` tags of the panel's client bundle, from the Vite dev server or
//! its build manifest.

use std::collections::HashMap;

use serde_json::Value;

/// Generates Vite dev-server `<script>` tags with React Fast Refresh preamble.
pub fn vite_dev_tags(origin: &str, entry: &str) -> String {
    let origin = origin.trim_end_matches('/');
    let refresh = format!(
        "import RefreshRuntime from \"{origin}/@react-refresh\";\
         RefreshRuntime.injectIntoGlobalHook(window);\
         window.$RefreshReg$ = () => {{}};\
         window.$RefreshSig$ = () => (type) => type;\
         window.__vite_plugin_react_preamble_installed__ = true;"
    );
    format!(
        "<script type=\"module\">{refresh}</script>\
         <script type=\"module\" src=\"{origin}/@vite/client\"></script>\
         <script type=\"module\" src=\"{origin}/{entry}\"></script>"
    )
}

/// Generates production `<link>` and `<script>` tags from a Vite manifest JSON file.
pub fn vite_manifest_tags(
    manifest_path: impl AsRef<std::path::Path>,
    entry: &str,
    base: &str,
) -> Result<String, String> {
    let raw = std::fs::read_to_string(manifest_path.as_ref())
        .map_err(|e| format!("Failed to read Vite manifest: {e}"))?;
    let manifest: HashMap<String, Value> =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid Vite manifest JSON: {e}"))?;
    let chunk = manifest
        .get(entry)
        .ok_or_else(|| format!("Entry \"{entry}\" not found in Vite manifest."))?;

    let mut tags = Vec::new();
    let collect_css = |c: &Value, out: &mut Vec<String>| {
        if let Some(css) = c.get("css").and_then(Value::as_array) {
            for file in css.iter().filter_map(Value::as_str) {
                out.push(format!("<link rel=\"stylesheet\" href=\"{base}{file}\">"));
            }
        }
    };

    collect_css(chunk, &mut tags);
    if let Some(imports) = chunk.get("imports").and_then(Value::as_array) {
        for key in imports.iter().filter_map(Value::as_str) {
            if let Some(imported) = manifest.get(key) {
                collect_css(imported, &mut tags);
                if let Some(file) = imported.get("file").and_then(Value::as_str) {
                    tags.push(format!(
                        "<link rel=\"modulepreload\" href=\"{base}{file}\">"
                    ));
                }
            }
        }
    }
    if let Some(file) = chunk.get("file").and_then(Value::as_str) {
        tags.push(format!(
            "<script type=\"module\" src=\"{base}{file}\"></script>"
        ));
    }
    Ok(tags.join(""))
}
