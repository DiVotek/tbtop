//! URLs of a panel's pages by page type: `PostEditPage::url(&s.ctx, &[("post", &5)])` is
//! `/admin/posts/5/edit`. PHP: `Page::url()` / `PageUrl::to`.
//!
//! Laravel for Rust's router has no route names, so a page URL is built from the page's
//! own `path()` and the panel prefix, the same pattern its routes are registered with.

use std::any::{Any, TypeId};
use std::fmt::Display;
use std::sync::Arc;

use crate::error::AdminError;

use super::panel::Page;

/// Why a page URL could not be built.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PageUrlError {
    /// The page type is not registered in the panel.
    #[error("page `{0}` is not registered in this panel")]
    NotRegistered(&'static str),
    /// A `{param}` of the page's path got no value, or an empty one.
    #[error("page `{page}` needs a value for `{{{param}}}`")]
    MissingParam { page: &'static str, param: String },
}

impl From<PageUrlError> for AdminError {
    fn from(err: PageUrlError) -> Self {
        Self::internal(err)
    }
}

/// The panel prefix and the path pattern of each registered page type.
#[derive(Debug, Default)]
pub struct PageUrls {
    prefix: String,
    pages: Vec<(TypeId, String)>,
}

impl PageUrls {
    pub(crate) fn new(prefix: &str, pages: &[Arc<dyn Page>]) -> Self {
        let pages = pages
            .iter()
            .map(|page| {
                let any: &dyn Any = page.as_ref();
                (any.type_id(), page.path().trim_matches('/').to_string())
            })
            .collect();
        Self {
            prefix: prefix.trim_end_matches('/').to_string(),
            pages,
        }
    }

    /// The URL of page `P`: each `{param}` of its path is filled from `params` (percent-
    /// encoded); params the path doesn't name go to the query string.
    pub fn to<P: Page>(&self, params: &[(&str, &dyn Display)]) -> Result<String, PageUrlError> {
        let page = std::any::type_name::<P>();
        let pattern = self
            .pages
            .iter()
            .find(|(id, _)| *id == TypeId::of::<P>())
            .map(|(_, path)| path.as_str())
            .ok_or(PageUrlError::NotRegistered(page))?;
        let values: Vec<(&str, String)> = params.iter().map(|(k, v)| (*k, v.to_string())).collect();
        let mut used = Vec::new();
        let mut segments = Vec::new();
        for seg in pattern.split('/').filter(|s| !s.is_empty()) {
            let Some(name) = seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
                segments.push(seg.to_string());
                continue;
            };
            let value = values
                .iter()
                .find(|(k, v)| *k == name && !v.is_empty())
                .map(|(_, v)| v)
                .ok_or_else(|| PageUrlError::MissingParam {
                    page,
                    param: name.to_string(),
                })?;
            used.push(name);
            segments.push(encode_segment(value));
        }
        let mut url = match (self.prefix.is_empty(), segments.is_empty()) {
            (true, true) => "/".to_string(),
            (false, true) => self.prefix.clone(),
            _ => format!("{}/{}", self.prefix, segments.join("/")),
        };
        let extra: Vec<_> = values.iter().filter(|(k, _)| !used.contains(k)).collect();
        if !extra.is_empty() {
            let mut query = url::form_urlencoded::Serializer::new(String::new());
            for (k, v) in extra {
                query.append_pair(k, v);
            }
            url = format!("{url}?{}", query.finish());
        }
        Ok(url)
    }
}

/// Percent-encodes everything but RFC 3986 unreserved characters.
fn encode_segment(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;

    use super::*;
    use crate::dsl::{Node, S};

    macro_rules! page {
        ($name:ident, $path:expr) => {
            struct $name;
            #[async_trait]
            impl Page for $name {
                fn path(&self) -> &str {
                    $path
                }
                fn title(&self) -> &str {
                    "t"
                }
                async fn structure(&self, s: &S) -> Result<Node, AdminError> {
                    Ok(s.stack(()))
                }
            }
        };
    }
    page!(Dashboard, "");
    page!(EditPost, "posts/{post}/edit");
    page!(Elsewhere, "nowhere");

    fn urls(prefix: &str) -> PageUrls {
        PageUrls::new(prefix, &[Arc::new(Dashboard), Arc::new(EditPost)])
    }

    #[test]
    fn fills_encodes_and_validates_params() {
        let urls = urls("/admin/");
        assert_eq!(urls.to::<Dashboard>(&[]).unwrap(), "/admin");
        assert_eq!(
            urls.to::<EditPost>(&[("post", &5)]).unwrap(),
            "/admin/posts/5/edit"
        );
        assert_eq!(
            urls.to::<EditPost>(&[("post", &"a b/c"), ("tab", &"seo & more")])
                .unwrap(),
            "/admin/posts/a%20b%2Fc/edit?tab=seo+%26+more"
        );
        assert!(matches!(
            urls.to::<EditPost>(&[]),
            Err(PageUrlError::MissingParam { param, .. }) if param == "post"
        ));
        assert!(matches!(
            urls.to::<EditPost>(&[("post", &"")]),
            Err(PageUrlError::MissingParam { .. })
        ));
        assert!(matches!(
            urls.to::<Elsewhere>(&[]),
            Err(PageUrlError::NotRegistered(_))
        ));
        assert_eq!(
            PageUrls::new("", &[Arc::new(Dashboard)])
                .to::<Dashboard>(&[])
                .unwrap(),
            "/"
        );
    }
}
