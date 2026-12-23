//! Downloads a URL into the media library (PHP `Media\UrlFetcher` + `Media\SsrfGuard`).
//!
//! Fetching a user-supplied URL from the server is an SSRF sink, so every guard here is
//! load-bearing: the host must resolve to public addresses only and the request is pinned to
//! the address that was checked (a later DNS answer cannot point it inward) and made directly
//! (`HTTP(S)_PROXY` is ignored, a proxy would resolve the host again), redirects are
//! refused (a `302` would escape that check), the size cap stops the transfer as soon as it
//! is crossed, and the stored type comes from the bytes' policy check, not the header alone.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use futures::StreamExt;
use laravel::http::client::{self, reqwest::redirect::Policy};
use laravel::time::ToSpan;
use url::{Host, Url};

use super::mime;
use crate::server::translate;

/// Why an import was refused; [`ImportError::message`] is PHP's
/// `admin.media.errors.{reason}` text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImportError {
    BlockedUrl,
    DownloadFailed,
    FileTooLarge,
    MimeNotAllowed,
    SvgInvalid,
}

impl ImportError {
    /// The refusal in the request's language.
    pub(crate) fn message(self) -> String {
        match self {
            Self::BlockedUrl => {
                translate::text("The URL is not allowed (blocked for security reasons).")
            }
            Self::DownloadFailed => {
                translate::text("Could not download the file from the given URL.")
            }
            Self::FileTooLarge => translate::text("The file exceeds the maximum allowed size."),
            Self::MimeNotAllowed => translate::text("This file type is not allowed."),
            Self::SvgInvalid => mime::Refused::InvalidSvg.message(),
        }
    }
}

/// What a URL import may fetch, from the panel's config.
pub(crate) struct ImportPolicy<'a> {
    pub accept: &'a [String],
    pub max_size: u64,
    pub allowed_hosts: &'a [String],
    pub timeout_seconds: u64,
    pub svg: &'a dyn super::SvgSanitizer,
}

/// A downloaded file: its name from the URL, its checked type and its bytes.
#[derive(Debug)]
pub(crate) struct Fetched {
    pub name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// Downloads `url` under `policy`.
pub(crate) async fn fetch(url: &Url, policy: &ImportPolicy<'_>) -> Result<Fetched, ImportError> {
    if !host_allowed(url, policy.allowed_hosts) {
        return Err(ImportError::BlockedUrl);
    }
    let accept = policy.accept;
    let (header, bytes) = download(url, policy.max_size, policy.timeout_seconds, |header| {
        header.is_empty() || mime::allows_announced(header, accept)
    })
    .await?;
    let name = file_name(url);
    let (mime, bytes) = mime::accepted(header.as_deref(), &name, bytes, policy.accept, policy.svg)
        .map_err(|refused| match refused {
            mime::Refused::NotAllowed => ImportError::MimeNotAllowed,
            mime::Refused::InvalidSvg => ImportError::SvgInvalid,
        })?;
    Ok(Fetched { name, mime, bytes })
}

/// The SSRF-guarded download itself: `url` from a public address only, pinned to it, no
/// proxy, no redirect, at most `max_size` bytes within `timeout_seconds`. `announced` may
/// refuse the announced `Content-Type` (its essence, `""` when absent) before the body is read.
/// Answers the essence and the bytes.
pub(crate) async fn download(
    url: &Url,
    max_size: u64,
    timeout_seconds: u64,
    announced: impl FnOnce(&str) -> bool,
) -> Result<(Option<String>, Vec<u8>), ImportError> {
    let seconds = timeout_seconds.clamp(1, 86_400);
    // The lookup counts toward the timeout too: a hung resolver is a failed download.
    let target = tokio::time::timeout(std::time::Duration::from_secs(seconds), pinned_target(url))
        .await
        .map_err(|_| ImportError::DownloadFailed)?
        .ok_or(ImportError::BlockedUrl)?;
    // Capped at a day: a bigger span is no timeout, and out of the time type's range.
    let timeout = i64::try_from(seconds).unwrap_or(86_400);
    let response = client::get(url.as_str())
        .timeout(timeout.seconds())
        .configure_transport(move |transport| {
            // A proxy would resolve the host itself and undo the pinning: connect directly.
            let transport = transport.redirect(Policy::none()).no_proxy();
            match &target {
                Target::Pinned(domain, addr) => transport.resolve(domain, *addr),
                Target::Literal => transport,
            }
        })
        .stream()
        .await
        .map_err(|_| ImportError::DownloadFailed)?;
    if !response.successful() {
        return Err(ImportError::DownloadFailed);
    }
    let header = response.header("content-type").map(mime::from_header);
    if !announced(header.as_deref().unwrap_or_default()) {
        return Err(ImportError::MimeNotAllowed);
    }
    let bytes = read_capped(response.chunks(), max_size).await?;
    Ok((header, bytes))
}

/// The body, stopped as soon as it passes `max` bytes.
async fn read_capped<S, B, E>(mut chunks: S, max: u64) -> Result<Vec<u8>, ImportError>
where
    S: futures::Stream<Item = Result<B, E>> + Unpin,
    B: AsRef<[u8]>,
{
    let mut body = Vec::new();
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.map_err(|_| ImportError::DownloadFailed)?;
        body.extend_from_slice(chunk.as_ref());
        if body.len() as u64 > max {
            return Err(ImportError::FileTooLarge);
        }
    }
    Ok(body)
}

/// How the request reaches the host: pinned to the checked address, or a literal IP.
enum Target {
    Pinned(String, SocketAddr),
    Literal,
}

/// PHP `SsrfGuard::pinnedDnsCurlOption`: an `http(s)` URL whose host is a public IP, or a
/// name (not `localhost`, `*.local`, `*.localhost`) whose every address is public. `None`
/// blocks it. The URL parser already turns hex, octal and integer hosts into IPs.
async fn pinned_target(url: &Url) -> Option<Target> {
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let port = url.port_or_known_default()?;
    match url.host()? {
        Host::Ipv4(ip) => is_public(IpAddr::V4(ip)).then_some(Target::Literal),
        Host::Ipv6(ip) => is_public(IpAddr::V6(ip)).then_some(Target::Literal),
        Host::Domain(domain) => {
            let domain = domain.to_ascii_lowercase();
            if domain == "localhost" || domain.ends_with(".local") || domain.ends_with(".localhost")
            {
                return None;
            }
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((domain.as_str(), port))
                .await
                .ok()?
                .collect();
            let first = *addrs.first()?;
            addrs
                .iter()
                .all(|a| is_public(a.ip()))
                .then_some(Target::Pinned(domain, first))
        }
    }
}

/// PHP `FILTER_FLAG_NO_PRIV_RANGE | FILTER_FLAG_NO_RES_RANGE`, plus the shared, benchmark,
/// documentation and multicast ranges no import has a reason to reach.
fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => is_public_v4(v4),
            None => is_public_v6(v6),
        },
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_multicast()
        || a == 0
        || a >= 240
        || (a == 100 && (64..128).contains(&b))
        || (a == 198 && (b == 18 || b == 19))
        || (a == 192 && b == 0 && ip.octets()[2] == 0))
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = embedded_v4(ip) {
        return is_public_v4(v4);
    }
    let first = ip.segments()[0];
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (first & 0xfe00) == 0xfc00
        || (first & 0xffc0) == 0xfe80
        || (first & 0xffc0) == 0xfec0
        || first == 0x2001 && matches!(ip.segments()[1], 0x0000 | 0x0db8)
        || ip.to_ipv4().is_some())
}

/// The IPv4 address a 6to4 (`2002::/16`) or NAT64 (`64:ff9b::/96`) address carries: a relay or
/// gateway on the route would deliver it there.
fn embedded_v4(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    let o = ip.octets();
    match ip.segments() {
        [0x2002, ..] => Some(Ipv4Addr::new(o[2], o[3], o[4], o[5])),
        [0x0064, 0xff9b, 0, 0, 0, 0, ..] => Some(Ipv4Addr::new(o[12], o[13], o[14], o[15])),
        _ => None,
    }
}

/// PHP `UrlFetcher::hostAllowed`: any host when the list is empty, else one matching a pattern.
pub(crate) fn host_allowed(url: &Url, allowed: &[String]) -> bool {
    if allowed.is_empty() {
        return true;
    }
    let host = url
        .host_str()
        .unwrap_or_default()
        .trim_matches(['[', ']'])
        .to_ascii_lowercase();
    allowed
        .iter()
        .any(|pattern| mime::fnmatch(&pattern.to_ascii_lowercase(), &host))
}

/// PHP `UrlFetcher::filenameFromUrl`: the last path segment with anything outside
/// `[A-Za-z0-9._-]` replaced, or `download_{time}.bin` when that leaves no extension.
pub(crate) fn file_name(url: &Url) -> String {
    let last = url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .unwrap_or_default();
    let decoded = percent_decoded(last);
    let sanitized: String = decoded
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if sanitized.contains('.') {
        sanitized
    } else {
        format!("download_{}.bin", chrono::Utc::now().timestamp())
    }
}

fn percent_decoded(segment: &str) -> String {
    url::form_urlencoded::parse(format!("x={segment}").as_bytes())
        .next()
        .map(|(_, v)| v.into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[tokio::test]
    async fn internal_and_odd_hosts_are_blocked() {
        for blocked in [
            "http://127.0.0.1/a.png",
            "http://localhost/a.png",
            "http://intranet.local/a.png",
            "http://app.localhost/a.png",
            "http://10.0.0.5/a.png",
            "http://192.168.1.1/a.png",
            "http://172.16.0.1/a.png",
            "http://169.254.169.254/latest/meta-data",
            "http://100.64.0.1/a.png",
            "http://0.0.0.0/a.png",
            "http://0x7f000001/a.png",
            "http://2130706433/a.png",
            "http://[::1]/a.png",
            "http://[fd00::1]/a.png",
            "http://[fe80::1]/a.png",
            "http://[::ffff:127.0.0.1]/a.png",
            "http://[2002:7f00:1::]/a.png",
            "http://[64:ff9b::7f00:1]/a.png",
            "http://[64:ff9b::a00:5]/a.png",
            "http://[2001:0:4136:e378:8000:63bf:3fff:fdd2]/a.png",
            "http://[fec0::1]/a.png",
            "ftp://93.184.216.34/a.png",
        ] {
            assert!(pinned_target(&url(blocked)).await.is_none(), "{blocked}");
        }
        assert!(
            pinned_target(&url("http://93.184.216.34/a.png"))
                .await
                .is_some()
        );
        assert!(
            pinned_target(&url("https://[2606:4700::1111]/a.png"))
                .await
                .is_some()
        );
    }

    #[test]
    fn allowed_hosts_are_fnmatch_patterns() {
        let allowed = vec!["*.example.com".to_string(), "CDN.test".to_string()];
        assert!(host_allowed(
            &url("https://img.example.com/a.png"),
            &allowed
        ));
        assert!(host_allowed(&url("https://cdn.test/a.png"), &allowed));
        assert!(!host_allowed(&url("https://example.org/a.png"), &allowed));
        assert!(host_allowed(&url("https://example.org/a.png"), &[]));
    }

    #[test]
    fn the_file_name_comes_from_the_url_path() {
        assert_eq!(
            file_name(&url("https://x.test/a/b/My%20Pic.png?x=1")),
            "My_Pic.png"
        );
        assert!(file_name(&url("https://x.test/")).starts_with("download_"));
        assert!(file_name(&url("https://x.test/noext")).ends_with(".bin"));
    }
}
