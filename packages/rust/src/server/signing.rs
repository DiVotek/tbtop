//! Temporary signed URLs for private upload previews
//! (`SignedUploadUrl` / `FieldUploadViewController` in the PHP package).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hmac::{Hmac, Mac};
use sha2::Sha256;

/// A signed preview URL lives this long (PHP `SignedUploadUrl::TTL_MINUTES`).
pub const UPLOAD_URL_TTL: Duration = Duration::from_secs(5 * 60);

/// Domain separator so a preview signature can never stand in for another HMAC made
/// with the application key.
const CONTEXT: &[u8] = b"tbtop.upload-view\0";

/// Why a signed URL was refused (all answer `403`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SignatureError {
    #[error("the URL carries no signature")]
    Missing,
    #[error("the signature does not match")]
    Invalid,
    #[error("the signed URL has expired")]
    Expired,
}

/// Signs and verifies URLs with the application key (HMAC-SHA256).
///
/// The signature covers the URL path — panel prefix, page path and field name — plus the
/// file path and the expiry, so it cannot be re-pointed at another panel, page, field, or
/// file, nor extended. Verification accepts the current and previous keys, so rotating
/// `APP_KEY` keeps fresh links working.
#[derive(Clone)]
pub struct UrlSigner {
    keys: Vec<Vec<u8>>,
}

impl std::fmt::Debug for UrlSigner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UrlSigner").finish_non_exhaustive()
    }
}

impl UrlSigner {
    /// `keys[0]` signs; every key verifies. Empty keys are ignored.
    pub fn new(keys: impl IntoIterator<Item = Vec<u8>>) -> Option<Self> {
        let keys: Vec<Vec<u8>> = keys.into_iter().filter(|k| !k.is_empty()).collect();
        (!keys.is_empty()).then_some(Self { keys })
    }

    /// `{url_path}?path=…&expires=…&signature=…`, valid for [`UPLOAD_URL_TTL`].
    pub fn sign_upload_view(&self, url_path: &str, file_path: &str) -> String {
        self.sign_upload_view_at(url_path, file_path, SystemTime::now())
    }

    pub(crate) fn sign_upload_view_at(
        &self,
        url_path: &str,
        file_path: &str,
        now: SystemTime,
    ) -> String {
        let expires = unix(now) + UPLOAD_URL_TTL.as_secs();
        let query = canonical_query(file_path, expires);
        let signature = hex(&self.mac(&self.keys[0], url_path, &query));
        format!("{url_path}?{query}&signature={signature}")
    }

    /// Checks the `path` / `expires` / `signature` query parameters of a view request.
    pub fn verify_upload_view(
        &self,
        url_path: &str,
        file_path: &str,
        expires: Option<&str>,
        signature: Option<&str>,
    ) -> Result<(), SignatureError> {
        self.verify_upload_view_at(url_path, file_path, expires, signature, SystemTime::now())
    }

    pub(crate) fn verify_upload_view_at(
        &self,
        url_path: &str,
        file_path: &str,
        expires: Option<&str>,
        signature: Option<&str>,
        now: SystemTime,
    ) -> Result<(), SignatureError> {
        let (Some(expires), Some(signature)) = (expires, signature) else {
            return Err(SignatureError::Missing);
        };
        let expires: u64 = expires.parse().map_err(|_| SignatureError::Invalid)?;
        let signature = unhex(signature).ok_or(SignatureError::Invalid)?;
        let query = canonical_query(file_path, expires);
        let matches = self.keys.iter().any(|key| {
            self.mac(key, url_path, &query)
                .verify_slice(&signature)
                .is_ok()
        });
        if !matches {
            return Err(SignatureError::Invalid);
        }
        // Only trust the expiry once its signature checks out.
        if unix(now) > expires {
            return Err(SignatureError::Expired);
        }
        Ok(())
    }

    fn mac(&self, key: &[u8], url_path: &str, query: &str) -> Hmac<Sha256> {
        let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts any key length");
        mac.update(CONTEXT);
        mac.update(url_path.trim_end_matches('/').as_bytes());
        mac.update(b"?");
        mac.update(query.as_bytes());
        mac
    }
}

fn canonical_query(file_path: &str, expires: u64) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .append_pair("path", file_path)
        .append_pair("expires", &expires.to_string())
        .finish()
}

fn unix(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn hex(mac: &Hmac<Sha256>) -> String {
    mac.clone()
        .finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signer() -> UrlSigner {
        UrlSigner::new([b"key-1".to_vec()]).unwrap()
    }

    fn parts(url: &str) -> (String, String, String, String) {
        let (path, query) = url.split_once('?').unwrap();
        let q: std::collections::HashMap<String, String> =
            url::form_urlencoded::parse(query.as_bytes())
                .into_owned()
                .collect();
        (
            path.into(),
            q["path"].clone(),
            q["expires"].clone(),
            q["signature"].clone(),
        )
    }

    #[test]
    fn a_signed_url_verifies_until_it_expires() {
        let now = SystemTime::now();
        let url = signer().sign_upload_view_at("/admin/posts/uploads/doc/view", "docs/a.pdf", now);
        let (path, file, exp, sig) = parts(&url);
        let s = signer();
        assert_eq!(
            s.verify_upload_view_at(&path, &file, Some(&exp), Some(&sig), now),
            Ok(())
        );
        let later = now + UPLOAD_URL_TTL + Duration::from_secs(2);
        assert_eq!(
            s.verify_upload_view_at(&path, &file, Some(&exp), Some(&sig), later),
            Err(SignatureError::Expired)
        );
    }

    #[test]
    fn tampering_with_any_bound_part_is_refused() {
        let now = SystemTime::now();
        let url = signer().sign_upload_view_at("/admin/posts/uploads/doc/view", "docs/a.pdf", now);
        let (path, file, exp, sig) = parts(&url);
        let s = signer();
        let bad =
            |p: &str, f: &str, e: &str| s.verify_upload_view_at(p, f, Some(e), Some(&sig), now);
        assert_eq!(bad(&path, "docs/b.pdf", &exp), Err(SignatureError::Invalid));
        assert_eq!(
            bad("/admin/posts/uploads/other/view", &file, &exp),
            Err(SignatureError::Invalid)
        );
        assert_eq!(
            bad("/billing/posts/uploads/doc/view", &file, &exp),
            Err(SignatureError::Invalid)
        );
        let extended = (exp.parse::<u64>().unwrap() + 3600).to_string();
        assert_eq!(bad(&path, &file, &extended), Err(SignatureError::Invalid));
        assert_eq!(
            s.verify_upload_view_at(&path, &file, None, None, now),
            Err(SignatureError::Missing)
        );
        let other_key = UrlSigner::new([b"key-2".to_vec()]).unwrap();
        assert_eq!(
            other_key.verify_upload_view_at(&path, &file, Some(&exp), Some(&sig), now),
            Err(SignatureError::Invalid)
        );
    }

    #[test]
    fn previous_keys_still_verify() {
        let now = SystemTime::now();
        let url = signer().sign_upload_view_at("/a/uploads/f/view", "x/y", now);
        let (path, file, exp, sig) = parts(&url);
        let rotated = UrlSigner::new([b"key-new".to_vec(), b"key-1".to_vec()]).unwrap();
        assert_eq!(
            rotated.verify_upload_view_at(&path, &file, Some(&exp), Some(&sig), now),
            Ok(())
        );
    }
}
