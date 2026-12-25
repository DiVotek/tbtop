//! The panel's Inertia middleware (`laravel::inertia`): asset version and root view.

use std::sync::Arc;

use laravel::inertia::{self, RootPage};
use laravel::view::Html;
use serde_json::Value;

use super::panel::PanelConfig;

/// Renders panel pages through Laravel for Rust's Inertia adapter, with the panel's own
/// root document (theme bootstrap, `head_html`, `<title>{page} — {brand}</title>`).
pub(crate) struct PanelInertia {
    config: Arc<PanelConfig>,
}

impl PanelInertia {
    pub(crate) fn new(config: Arc<PanelConfig>) -> Self {
        Self { config }
    }

    fn theme_script(&self) -> String {
        let appearance = &self.config.appearance;
        if !appearance.dark_mode {
            return String::new();
        }
        let default_theme = &appearance.default_theme;
        format!(
            "<script>(function(){{\
            var m=document.cookie.match(/(?:^|;\\s*)tbtop_theme=([^;]*)/);\
            var t=m&&m[1]?m[1]:\"{default_theme}\";\
            var d=t==='dark'||(t==='system'&&window.matchMedia('(prefers-color-scheme: dark)').matches);\
            document.documentElement.classList.toggle('dark',d);\
            }})();</script>"
        )
    }
}

impl inertia::Middleware for PanelInertia {
    fn root_view(&self, page: &RootPage<'_>) -> laravel::Result<Html> {
        let props = &page.page().props;
        let prop = |key: &str| props.get(key).and_then(Value::as_str).unwrap_or_default();
        let lang = prop("locale").replace('_', "-");
        let title = escape_html(prop("title"));
        let brand = escape_html(&self.config.brand.name);
        let head_extra = self.config.head_html.as_deref().unwrap_or("");
        let client = match self.config.client {
            super::panel::PanelClient::Embedded => super::panel::client_head_tags(|path| {
                laravel::url::vendor_asset(super::panel::CLIENT_NAMESPACE, path)
            }),
            super::panel::PanelClient::Host => String::new(),
        };
        let style_class = self.config.appearance.style_preset_class();
        Ok(Html::raw(format!(
            "<!DOCTYPE html><html lang=\"{lang}\" class=\"{style_class}\">\
             <head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
             {theme}<title>{title} — {brand}</title>{client}{head}{head_extra}</head>\
             <body class=\"font-sans antialiased\">{body}</body></html>",
            theme = self.theme_script(),
            head = page.head(),
            body = page.body(),
        )))
    }

    /// `None` falls back to the Vite manifest hash, as the host's own middleware does.
    fn version(&self) -> Option<String> {
        self.config.inertia_version.clone()
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
