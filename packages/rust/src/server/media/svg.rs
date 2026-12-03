//! SVG sanitizing (PHP `Media\SvgSanitizer`, on `enshrined/svg-sanitize`'s allowlist): an
//! uploaded SVG is stored only after its active content is stripped, so it can be served from
//! the public disk and shown inline without a script running.

use quick_xml::Reader;
use quick_xml::Writer;
use quick_xml::events::attributes::Attribute;
use quick_xml::events::{BytesStart, BytesText, Event};

/// Turns an uploaded SVG into one that is safe to serve, or refuses it.
///
/// The panel's default is [`DefaultSvgSanitizer`]; `TabletopAdmin::svg_sanitizer` replaces it
/// for both the media library and upload fields.
pub trait SvgSanitizer: Send + Sync {
    /// The cleaned document, or `None` when the bytes are not an SVG it can clean (the upload
    /// is refused with `422` "This file is corrupted or is not a valid SVG.").
    fn sanitize(&self, svg: &[u8]) -> Option<Vec<u8>>;
}

/// The built-in sanitizer, matching the PHP and Go stacks:
///
/// - strict XML: malformed markup, a `DOCTYPE` (and so any entity) or a root other than
///   `<svg>` is refused;
/// - elements outside `enshrined/svg-sanitize`'s allowlist are dropped with their subtree
///   (`script`, `foreignObject`, `iframe`, `animate`, `set`, ...);
/// - `on*` attributes, prefixes other than `xmlns`/`xlink`/`xml`, `href`/`src` that are not a
///   `#fragment` (an `<image>` may also hold a base64 PNG/JPEG/GIF/WebP data URL), any value
///   with `javascript:`, `vbscript:` or `data:`, and CSS with `@import`, `expression(`,
///   `behavior:`, `-moz-binding` or a `url()` that is not a `#fragment` are dropped;
/// - comments and processing instructions are dropped.
#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultSvgSanitizer;

impl SvgSanitizer for DefaultSvgSanitizer {
    fn sanitize(&self, svg: &[u8]) -> Option<Vec<u8>> {
        sanitize(svg)
    }
}

const ELEMENTS: [&str; 73] = [
    "a",
    "circle",
    "clippath",
    "defs",
    "desc",
    "ellipse",
    "feblend",
    "fecolormatrix",
    "fecomponenttransfer",
    "fecomposite",
    "feconvolvematrix",
    "fediffuselighting",
    "fedisplacementmap",
    "fedistantlight",
    "fedropshadow",
    "feflood",
    "fefunca",
    "fefuncb",
    "fefuncg",
    "fefuncr",
    "fegaussianblur",
    "feimage",
    "femerge",
    "femergenode",
    "femorphology",
    "feoffset",
    "fepointlight",
    "fespecularlighting",
    "fespotlight",
    "fetile",
    "feturbulence",
    "filter",
    "font",
    "font-face",
    "font-face-format",
    "font-face-name",
    "font-face-src",
    "font-face-uri",
    "g",
    "glyph",
    "glyphref",
    "hkern",
    "image",
    "line",
    "lineargradient",
    "marker",
    "mask",
    "metadata",
    "missing-glyph",
    "mpath",
    "path",
    "pattern",
    "polygon",
    "polyline",
    "radialgradient",
    "rect",
    "stop",
    "style",
    "svg",
    "switch",
    "symbol",
    "text",
    "textpath",
    "title",
    "tref",
    "tspan",
    "use",
    "view",
    "vkern",
    "altglyph",
    "altglyphdef",
    "altglyphitem",
    "kern",
];

/// Whether an upload is to be handled as SVG (PHP `SvgSanitizer::looksLikeSvg`): a text
/// payload with an `<svg` tag, or an `.svg`/`.svgz` name, whatever type the client claimed.
/// A file with a raster signature is not, so a polyglot behind a PNG header is stored by
/// that type, never as SVG.
pub(crate) fn looks_like_svg(bytes: &[u8], name: &str) -> bool {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    // An SVG name always takes the SVG path, so a raster renamed `.svg` is `svg_invalid`,
    // as in PHP; only the content sniff skips raster files.
    if ext == "svg" || ext == "svgz" {
        return true;
    }
    !image_signature(bytes) && !bytes.contains(&0) && contains_ignore_case(bytes, b"<svg")
}

fn image_signature(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(b"GIF87a")
        || bytes.starts_with(b"GIF89a")
        || (bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}

fn contains_ignore_case(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

/// A value with every ASCII whitespace and control character removed, lowercased: how a
/// browser reads `java\tscript:` or `JaVaScRiPt:`.
fn squashed(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .flat_map(char::to_lowercase)
        .collect()
}

/// CSS as a browser tokenizes it for these checks: comments dropped and backslash escapes
/// decoded (`u\\72l(` is `url(`, `@\\69mport` is `@import`).
fn css_unescaped(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut prev = '\0';
                for c in chars.by_ref() {
                    if prev == '*' && c == '/' {
                        break;
                    }
                    prev = c;
                }
            }
            '\\' => {
                let mut hex = String::new();
                while hex.len() < 6 && chars.peek().is_some_and(char::is_ascii_hexdigit) {
                    hex.extend(chars.next());
                }
                if hex.is_empty() {
                    // `\` + newline is a line continuation; any other character stands for itself.
                    match chars.next() {
                        Some('\n' | '\r' | '\x0c') | None => {}
                        Some(other) => out.push(other),
                    }
                    continue;
                }
                if chars.peek().is_some_and(|c| c.is_ascii_whitespace()) {
                    chars.next();
                }
                let code = u32::from_str_radix(&hex, 16).unwrap_or(0xFFFD);
                out.push(
                    char::from_u32(code)
                        .filter(|c| *c != '\0')
                        .unwrap_or('\u{FFFD}'),
                );
            }
            other => out.push(other),
        }
    }
    out
}

/// CSS a browser could load or run code from: imports, legacy script hooks, or a `url()`
/// that is not a same-document `#fragment`.
fn unsafe_css(value: &str) -> bool {
    let css = squashed(&css_unescaped(value));
    if ["@import", "expression(", "behavior:", "-moz-binding"]
        .iter()
        .any(|bad| css.contains(bad))
    {
        return true;
    }
    css.match_indices("url(").any(|(at, _)| {
        let target = css[at + 4..].trim_start_matches(['"', '\'']);
        !target.starts_with('#')
    })
}

fn safe_data_image(value: &str) -> bool {
    let value = squashed(value);
    ["png", "jpeg", "jpg", "gif", "webp"]
        .iter()
        .any(|kind| value.starts_with(&format!("data:image/{kind};base64,")))
}

/// Whether the attribute stays on `element`; `None` when the markup is broken.
fn keep_attribute(element: &str, attr: &Attribute<'_>) -> Option<bool> {
    let name = std::str::from_utf8(attr.key.as_ref())
        .ok()?
        .to_ascii_lowercase();
    let value = attr.unescape_value().ok()?;
    let (prefix, local) = name.split_once(':').unwrap_or(("", &name));
    if !matches!(prefix, "" | "xmlns" | "xlink" | "xml") || local.starts_with("on") {
        return Some(false);
    }
    if name == "xmlns" || prefix == "xmlns" {
        return Some(true);
    }
    if local == "href" || local == "src" {
        let target = value.trim();
        return Some(target.starts_with('#') || (element == "image" && safe_data_image(target)));
    }
    let squashed = squashed(&value);
    if ["javascript:", "vbscript:", "data:"]
        .iter()
        .any(|bad| squashed.contains(bad))
    {
        return Some(false);
    }
    Some(!unsafe_css(&value))
}

/// The element with only its kept attributes; `None` when the markup is broken.
fn cleaned(start: &BytesStart<'_>, element: &str) -> Option<BytesStart<'static>> {
    let name = std::str::from_utf8(start.name().as_ref()).ok()?.to_string();
    let mut out = BytesStart::new(name);
    for attr in start.attributes() {
        let attr = attr.ok()?;
        if keep_attribute(element, &attr)? {
            out.push_attribute(Attribute {
                key: attr.key,
                value: attr.value.into_owned().into(),
            });
        }
    }
    Some(out)
}

fn sanitize(svg: &[u8]) -> Option<Vec<u8>> {
    let svg = svg.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(svg);
    let text = std::str::from_utf8(svg).ok()?;
    let mut reader = Reader::from_str(text);
    reader.config_mut().check_end_names = true;
    let mut writer = Writer::new(Vec::new());
    // Open elements, and how deep inside a dropped subtree we are.
    let mut open: Vec<String> = Vec::new();
    let mut skipping = 0usize;
    let mut seen_root = false;
    // The text of the open `<style>`, checked as a whole when it closes: quick-xml splits it
    // at comments and CDATA, and `@im<!---->port` is one `@import` once the comment is gone.
    let mut style = String::new();

    loop {
        let event = reader.read_event().ok()?;
        let outside_root = open.is_empty() && skipping == 0;
        match event {
            Event::Eof => break,
            Event::DocType(_) => return None,
            Event::Comment(_) | Event::PI(_) => {}
            Event::Decl(decl) => {
                if seen_root {
                    return None;
                }
                writer.write_event(Event::Decl(decl)).ok()?;
            }
            Event::Start(_) if skipping > 0 => skipping += 1,
            Event::Empty(_) if skipping > 0 => {}
            Event::Start(ref start) | Event::Empty(ref start) => {
                let element = std::str::from_utf8(start.local_name().as_ref())
                    .ok()?
                    .to_ascii_lowercase();
                let is_start = matches!(event, Event::Start(_));
                if outside_root {
                    if seen_root || element != "svg" || start.name().prefix().is_some() {
                        return None;
                    }
                    seen_root = true;
                }
                let allowed =
                    start.name().prefix().is_none() && ELEMENTS.contains(&element.as_str());
                if !allowed {
                    // Still parse its attributes, so broken markup is refused.
                    for attr in start.attributes() {
                        attr.ok()?;
                    }
                    if is_start {
                        skipping = 1;
                    }
                    continue;
                }
                let kept = cleaned(start, &element)?;
                if is_start {
                    open.push(element);
                    writer.write_event(Event::Start(kept)).ok()?;
                } else {
                    writer.write_event(Event::Empty(kept)).ok()?;
                }
            }
            Event::End(end) => {
                if skipping > 0 {
                    skipping -= 1;
                    continue;
                }
                if open.pop()? == "style" {
                    let css = std::mem::take(&mut style);
                    if !unsafe_css(&css) {
                        writer.write_event(Event::Text(BytesText::new(&css))).ok()?;
                    }
                }
                writer.write_event(Event::End(end)).ok()?;
            }
            Event::Text(t) => {
                let content = t.unescape().ok()?;
                if outside_root {
                    if !content.trim().is_empty() {
                        return None;
                    }
                    continue;
                }
                if skipping > 0 {
                    continue;
                }
                if open.last().is_some_and(|e| e == "style") {
                    style.push_str(&content);
                    continue;
                }
                writer.write_event(Event::Text(t)).ok()?;
            }
            Event::CData(c) => {
                if outside_root {
                    return None;
                }
                let content = std::str::from_utf8(&c).ok()?;
                if skipping > 0 {
                    continue;
                }
                if open.last().is_some_and(|e| e == "style") {
                    style.push_str(content);
                    continue;
                }
                writer.write_event(Event::CData(c)).ok()?;
            }
        }
    }
    (seen_root && open.is_empty() && skipping == 0).then(|| writer.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(svg: &str) -> Option<String> {
        DefaultSvgSanitizer
            .sanitize(svg.as_bytes())
            .map(|b| String::from_utf8(b).expect("utf-8"))
    }

    #[test]
    fn a_plain_svg_keeps_its_shapes() {
        let svg = r##"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 10 10"><defs><linearGradient id="g"><stop offset="0"/></linearGradient></defs><rect width="10" height="10" fill="url(#g)"/><use xlink:href="#g"/></svg>"##;
        assert_eq!(clean(svg).as_deref(), Some(svg));
    }

    #[test]
    fn scripts_handlers_and_foreign_content_are_stripped() {
        let out = clean(
            r#"<svg onload="alert(1)"><script>alert(2)</script><foreignObject><iframe src="x"/></foreignObject><a href="javascript:alert(3)"><rect onclick="x()" width="1"/></a><animate attributeName="href" to="javascript:alert(4)"/><!-- c --><?pi x?></svg>"#,
        )
        .expect("cleaned");
        assert_eq!(out, r#"<svg><a><rect width="1"/></a></svg>"#);
    }

    #[test]
    fn style_text_is_checked_whole_across_comments_and_cdata() {
        assert_eq!(
            clean("<svg><style>@im<!---->port 'http://evil/x.css';</style></svg>").as_deref(),
            Some("<svg><style></style></svg>")
        );
        assert_eq!(
            clean("<svg><style>@im<![CDATA[port 'http://evil/x.css';]]></style></svg>").as_deref(),
            Some("<svg><style></style></svg>")
        );
        assert_eq!(
            clean("<svg><style>.a<![CDATA[>b]]>{fill:red}</style></svg>").as_deref(),
            Some("<svg><style>.a&gt;b{fill:red}</style></svg>")
        );
    }

    #[test]
    fn escaped_or_commented_css_is_still_caught() {
        for css in [
            r"fill:u\72l(http://evil/x.png)",
            r"fill:\75 \72 \6c (http://evil/x.png)",
            r"fill:u\rl(http://evil/x.png)",
            "@\\69mport 'x.css'",
            "@im\\\nport 'x.css'",
            "fill:ur/**/l(http://evil/x.png)",
            r"width:e\78pression(alert(1))",
        ] {
            assert!(unsafe_css(css), "{css}");
        }
        assert!(!unsafe_css(r"fill:u\72l(#grad)"));
        assert!(!unsafe_css(r"content:'\2014'"));
    }

    #[test]
    fn references_and_css_must_stay_in_the_document() {
        let out = clean(
            r##"<svg><image href="data:image/png;base64,AAAA"/><image href="https://evil/x.png"/><use href="data:image/svg+xml;base64,AA"/><rect style="fill:url(http://x)" fill="url( '#ok')"/><style>@import url(x.css);</style><style>.a{fill:red}</style><g x:evil="1" xml:space="preserve"/></svg>"##,
        )
        .expect("cleaned");
        assert_eq!(
            out,
            r##"<svg><image href="data:image/png;base64,AAAA"/><image/><use/><rect fill="url( '#ok')"/><style></style><style>.a{fill:red}</style><g xml:space="preserve"/></svg>"##
        );
    }

    #[test]
    fn broken_or_dangerous_documents_are_refused() {
        for svg in [
            "<svg><rect></svg>",
            "<svg>",
            "<html><svg/></html>",
            r#"<!DOCTYPE svg [<!ENTITY x SYSTEM "file:///etc/passwd">]><svg>&x;</svg>"#,
            "<svg/><svg/>",
            "text<svg/>",
            "<svg a='1' a='2'/>",
            "not svg at all",
        ] {
            assert_eq!(clean(svg), None, "{svg}");
        }
    }

    #[test]
    fn svg_is_told_by_its_name_or_by_content_outside_raster_files() {
        assert!(looks_like_svg(b"<!-- x --><SVG/>", "a.txt"));
        assert!(looks_like_svg(b"\0\x01", "logo.SVG"));
        assert!(!looks_like_svg(b"\x89PNG\r\n\x1a\n<svg onload=x>", "a.png"));
        assert!(looks_like_svg(b"\x89PNG\r\n\x1a\n", "a.svg"));
        assert!(!looks_like_svg(b"plain text", "a.txt"));
    }
}
