//! What the media library takes in (PHP `Media\MimePolicy`): active markup never, the rest by
//! the panel's accept list, and the stored extension from the allowed type.

/// The accept list PHP ships in `tbtop-admin.media.accept`.
pub(crate) const DEFAULT_ACCEPT: [&str; 10] = [
    "image/*",
    "application/pdf",
    "text/*",
    "application/msword",
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "application/vnd.ms-excel",
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "application/zip",
    "audio/*",
    "video/*",
];

/// The bare type of a `Content-Type` header, lowercased and without parameters
/// (`"image/PNG; charset=binary"` → `"image/png"`).
pub(crate) fn from_header(header: &str) -> String {
    header
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

/// Whether a file of this type may be stored. HTML and the XML family run script when served
/// from the public disk, so they are refused even when `accept` allows `text/*` or is empty.
/// SVG is refused here too: it only gets in through [`accepted`], which sanitizes it. An empty
/// `accept` allows every other type.
pub(crate) fn allows(mime: &str, accept: &[String]) -> bool {
    let mime = from_header(mime);
    if is_active_markup(&mime) {
        return false;
    }
    accept.is_empty() || accept.iter().any(|pattern| fnmatch(pattern, &mime))
}

/// HTML and every XML type, SVG (`image/svg+xml`) included.
fn is_active_markup(mime: &str) -> bool {
    matches!(
        mime,
        "text/html" | "text/xml" | "text/xsl" | "application/xml" | "application/xhtml+xml"
    ) || mime.ends_with("+xml")
}

/// The type an upload is stored as: the client's `Content-Type` (or, when it sends none or
/// `application/octet-stream`, the type its file name maps to), refused when the file name
/// or the first bytes say it is markup, since the header and the name both come from the
/// client. `None` when the policy refuses it.
pub(crate) fn checked(
    content_type: Option<&str>,
    name: &str,
    bytes: &[u8],
    accept: &[String],
) -> Option<String> {
    let by_name = mime_guess::from_path(name)
        .first()
        .map(|m| m.essence_str().to_string());
    // A client that sends no specific type gets the one its file name maps to.
    let mime = match content_type.map(from_header) {
        Some(m) if !m.is_empty() && m != "application/octet-stream" => m,
        _ => by_name
            .clone()
            .unwrap_or_else(|| "application/octet-stream".into()),
    };
    if by_name.as_deref().is_some_and(is_active_markup) || looks_like_markup(bytes) {
        return None;
    }
    allows(&mime, accept).then_some(mime)
}

/// Why an upload is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refused {
    /// PHP `admin.media.errors.mime_not_allowed`.
    NotAllowed,
    /// PHP `admin.media.errors.svg_invalid`.
    InvalidSvg,
}

impl Refused {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::NotAllowed => "This file type is not allowed.",
            Self::InvalidSvg => "This file is corrupted or is not a valid SVG.",
        }
    }
}

/// Whether a `Content-Type` header may announce an acceptable file: [`allows`], plus SVG
/// when the accept list takes it (its bytes are sanitized once they arrive).
pub(crate) fn allows_announced(mime: &str, accept: &[String]) -> bool {
    let mime = from_header(mime);
    if mime == SVG {
        return accepts_svg(accept);
    }
    allows(&mime, accept)
}

const SVG: &str = "image/svg+xml";

fn accepts_svg(accept: &[String]) -> bool {
    accept.is_empty() || accept.iter().any(|pattern| fnmatch(pattern, SVG))
}

/// The type and bytes an upload is stored as (PHP `MimePolicy` + `SvgSanitizer`): a file that
/// looks like SVG by its content or name is stored as `image/svg+xml` once `svg` cleans it;
/// anything else goes through [`checked`].
pub(crate) fn accepted(
    content_type: Option<&str>,
    name: &str,
    bytes: Vec<u8>,
    accept: &[String],
    svg: &dyn super::SvgSanitizer,
) -> Result<(String, Vec<u8>), Refused> {
    if super::svg::looks_like_svg(&bytes, name) {
        if !accepts_svg(accept) {
            return Err(Refused::NotAllowed);
        }
        return svg
            .sanitize(&bytes)
            .map(|clean| (SVG.to_string(), clean))
            .ok_or(Refused::InvalidSvg);
    }
    match checked(content_type, name, &bytes, accept) {
        Some(mime) => Ok((mime, bytes)),
        None => Err(Refused::NotAllowed),
    }
}

/// Whether the bytes open like an HTML, XML or SVG document (after a BOM and whitespace).
fn looks_like_markup(bytes: &[u8]) -> bool {
    let start = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let start = start.trim_ascii_start();
    let head: Vec<u8> = start.iter().take(16).map(u8::to_ascii_lowercase).collect();
    [
        &b"<!doctype"[..],
        b"<html",
        b"<?xml",
        b"<svg",
        b"<script",
        b"<head",
        b"<body",
        b"<iframe",
    ]
    .iter()
    .any(|tag| head.starts_with(tag))
}

/// The stored file's extension, from its allowed type: the client's extension when it maps
/// to that type (`photo.jpeg` stays `jpeg`), else the type's first known one, else `bin`.
pub(crate) fn extension(mime: &str, name: &str) -> String {
    let mime = from_header(mime);
    let client = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .filter(|ext| {
            !ext.is_empty() && ext.len() <= 8 && ext.bytes().all(|b| b.is_ascii_alphanumeric())
        });
    if let Some(ext) = client
        && mime_guess::from_ext(&ext)
            .iter()
            .any(|m| m.essence_str() == mime)
    {
        return ext;
    }
    mime_guess::get_mime_extensions_str(&mime)
        .and_then(|exts| exts.first())
        .map_or_else(|| "bin".to_string(), |ext| (*ext).to_string())
}

/// PHP `fnmatch` without flags, for accept patterns: `*`, `?` and literal characters.
pub(crate) fn fnmatch(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut pi, mut ti) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        match p.get(pi) {
            Some('*') => {
                star = Some((pi, ti));
                pi += 1;
            }
            Some(&c) if c == '?' || c == t[ti] => {
                pi += 1;
                ti += 1;
            }
            _ => match star {
                Some((sp, st)) => {
                    pi = sp + 1;
                    ti = st + 1;
                    star = Some((sp, st + 1));
                }
                None => return false,
            },
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> Vec<String> {
        DEFAULT_ACCEPT.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn active_markup_is_refused_even_with_an_empty_accept_list() {
        for mime in [
            "text/html",
            "TEXT/HTML; charset=utf-8",
            "text/xml",
            "text/xsl",
            "application/xml",
            "application/xhtml+xml",
            "application/rss+xml",
            "image/svg+xml",
        ] {
            assert!(!allows(mime, &[]), "{mime}");
            assert!(!allows(mime, &["*".into()]), "{mime}");
        }
        assert!(allows("application/x-anything", &[]));
    }

    #[test]
    fn the_accept_list_is_an_allowlist_of_fnmatch_patterns() {
        let accept = defaults();
        assert!(allows("image/png", &accept));
        assert!(allows("text/plain", &accept));
        assert!(allows("application/pdf", &accept));
        assert!(!allows("application/x-msdownload", &accept));
        assert!(!allows("text/html", &accept));
    }

    #[test]
    fn a_markup_name_or_body_is_refused_whatever_the_header_says() {
        let accept = defaults();
        let png = b"\x89PNG\r\n\x1a\n";
        assert_eq!(
            checked(Some("image/png"), "a.png", png, &accept).as_deref(),
            Some("image/png")
        );
        assert_eq!(checked(Some("image/png"), "x.html", png, &accept), None);
        assert_eq!(checked(Some("image/png"), "x.svg", png, &accept), None);
        assert_eq!(
            checked(
                Some("image/png"),
                "x.png",
                b"\xEF\xBB\xBF  <!DOCTYPE html>",
                &accept
            ),
            None
        );
        assert_eq!(
            checked(
                Some("text/plain"),
                "x.txt",
                b"<svg onload=alert(1)>",
                &accept
            ),
            None
        );
        assert_eq!(checked(None, "x.bin", b"MZ", &accept), None);
        assert_eq!(
            checked(Some("application/octet-stream"), "a.pdf", b"%PDF", &accept).as_deref(),
            Some("application/pdf")
        );
    }

    #[test]
    fn svg_is_stored_only_sanitized_and_only_when_accepted() {
        let svg = crate::server::media::DefaultSvgSanitizer;
        let accept = defaults();
        let (mime, bytes) = accepted(
            Some("text/plain"),
            "logo.txt",
            br#"<svg onload="alert(1)"><circle r="1"/></svg>"#.to_vec(),
            &accept,
            &svg,
        )
        .expect("sanitized");
        assert_eq!(
            (mime.as_str(), &bytes[..]),
            ("image/svg+xml", &br#"<svg><circle r="1"/></svg>"#[..])
        );
        assert_eq!(extension(&mime, "logo.txt"), "svg");

        let broken = accepted(None, "a.svg", b"<svg><g></svg>".to_vec(), &accept, &svg);
        assert_eq!(broken, Err(Refused::InvalidSvg));
        let renamed_png = accepted(None, "a.svg", b"\x89PNG\r\n\x1a\n".to_vec(), &accept, &svg);
        assert_eq!(renamed_png, Err(Refused::InvalidSvg));
        let pdf_only = ["application/pdf".to_string()];
        let refused = accepted(None, "a.svg", b"<svg/>".to_vec(), &pdf_only, &svg);
        assert_eq!(refused, Err(Refused::NotAllowed));
        assert!(allows_announced("image/svg+xml; charset=utf-8", &accept));
        assert!(!allows_announced("image/svg+xml", &pdf_only));
        assert!(!allows_announced("text/html", &accept));
    }

    #[test]
    fn the_stored_extension_comes_from_the_allowed_type() {
        assert_eq!(extension("image/png", "evil.html"), "png");
        assert_eq!(extension("image/jpeg", "photo.JPEG"), "jpeg");
        assert_eq!(extension("image/png", "noext"), "png");
        assert_eq!(extension("application/x-unknown-thing", "a.exe"), "bin");
    }
}
