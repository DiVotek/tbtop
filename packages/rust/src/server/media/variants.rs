//! Resized image variants (PHP `ConversionProfile` + `ImageSizes`): each profile scales a
//! raster upload to fit inside its box, never up, and stores it next to the original as
//! `{dir}/{stem}-{profile}.{ext}`.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageReader};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::error::StorageError;
use crate::server::panel::Disk;

/// The encoding of a variant (PHP `tbtop-admin.media.conversions.format`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConversionFormat {
    /// Lossless WebP: the encoder this crate links has no lossy mode, so `quality` does not
    /// apply (PHP's GD encodes lossy WebP at quality 80).
    #[default]
    Webp,
    /// JPEG at `quality` (82 when unset, as in PHP); transparency is flattened.
    Jpeg,
    Png,
}

impl ConversionFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Webp => "webp",
            Self::Jpeg => "jpg",
            Self::Png => "png",
        }
    }

    fn mime(self) -> &'static str {
        match self {
            Self::Webp => "image/webp",
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
        }
    }
}

/// One conversion profile (PHP `tbtop-admin.media.profiles` entry).
///
/// ```
/// use tbtop_admin::server::media::{ConversionFormat, ConversionProfile};
///
/// let thumb = ConversionProfile::fit(320, 320);
/// let hero = ConversionProfile::width(1600).format(ConversionFormat::Jpeg).quality(85);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct ConversionProfile {
    max_width: u32,
    max_height: Option<u32>,
    format: ConversionFormat,
    quality: Option<u8>,
}

impl ConversionProfile {
    /// Scales to fit inside `max_width` x `max_height` (PHP `[w, h]`).
    pub fn fit(max_width: u32, max_height: u32) -> Self {
        Self {
            max_width: max_width.max(1),
            max_height: Some(max_height.max(1)),
            format: ConversionFormat::default(),
            quality: None,
        }
    }

    /// A width-only responsive profile (PHP `[w]`), the kind a srcset is built from: skipped
    /// for an image no wider than `max_width`.
    pub fn width(max_width: u32) -> Self {
        Self {
            max_width: max_width.max(1),
            max_height: None,
            format: ConversionFormat::default(),
            quality: None,
        }
    }

    pub fn format(mut self, format: ConversionFormat) -> Self {
        self.format = format;
        self
    }

    /// JPEG quality, 1 to 100.
    pub fn quality(mut self, quality: u8) -> Self {
        self.quality = Some(quality.clamp(1, 100));
        self
    }

    /// The variant's size for a `width` x `height` original, or `None` when a responsive
    /// profile would not make it narrower.
    fn target(&self, width: u32, height: u32) -> Option<(u32, u32)> {
        if self.max_height.is_none() && width <= self.max_width {
            return None;
        }
        let height_scale = self
            .max_height
            .map_or(1.0, |h| f64::from(h) / f64::from(height));
        let scale = (f64::from(self.max_width) / f64::from(width))
            .min(height_scale)
            .min(1.0);
        let side = |n: u32| ((f64::from(n) * scale).round() as u32).max(1);
        Some((side(width), side(height)))
    }
}

/// PHP's default `media.profiles`: `thumb` [320, 320], `sm` [640], `md` [1024], `lg` [1600].
pub fn default_profiles() -> IndexMap<String, ConversionProfile> {
    IndexMap::from([
        ("thumb".to_string(), ConversionProfile::fit(320, 320)),
        ("sm".to_string(), ConversionProfile::width(640)),
        ("md".to_string(), ConversionProfile::width(1024)),
        ("lg".to_string(), ConversionProfile::width(1600)),
    ])
}

/// A stored variant, as the `sizes` column keeps it (PHP's `Variant` shape).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredVariant {
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub mime: String,
}

struct Rendered {
    name: String,
    format: ConversionFormat,
    width: u32,
    height: u32,
    bytes: Vec<u8>,
}

/// Writes the variants of the image stored at `path` to `disk`. A file that is not a
/// decodable raster image (a PDF, an SVG, a broken PNG) has none. If a write fails, the
/// variants already written are deleted and the error is returned.
pub(crate) async fn generate(
    disk: &dyn Disk,
    path: &str,
    bytes: &[u8],
    profiles: &IndexMap<String, ConversionProfile>,
) -> Result<IndexMap<String, StoredVariant>, StorageError> {
    if profiles.is_empty() || image::guess_format(bytes).is_err() {
        return Ok(IndexMap::new());
    }
    let (source, profiles) = (bytes.to_vec(), profiles.clone());
    let rendered = tokio::task::spawn_blocking(move || render(&source, &profiles))
        .await
        .map_err(|e| StorageError::Backend(e.into()))?;

    let (stem, _) = path.rsplit_once('.').unwrap_or((path, ""));
    let mut stored = IndexMap::new();
    for variant in rendered {
        let variant_path = format!("{stem}-{}.{}", variant.name, variant.format.extension());
        if let Err(e) = disk.put(&variant_path, variant.bytes).await {
            delete_all(disk, stored.values()).await;
            return Err(e);
        }
        stored.insert(
            variant.name,
            StoredVariant {
                path: variant_path,
                width: variant.width,
                height: variant.height,
                mime: variant.format.mime().to_string(),
            },
        );
    }
    Ok(stored)
}

/// Deletes variant files, logging (not returning) a failure: the caller is already cleaning
/// up after another error, or the row no longer points at them.
pub(crate) async fn delete_all<'a>(
    disk: &dyn Disk,
    variants: impl IntoIterator<Item = &'a StoredVariant>,
) {
    for variant in variants {
        if let Err(e) = disk.delete(&variant.path).await {
            tracing::warn!(path = %variant.path, error = %e, "media.variant_delete_failed");
        }
    }
}

fn render(bytes: &[u8], profiles: &IndexMap<String, ConversionProfile>) -> Vec<Rendered> {
    let Some(source) = decode(bytes) else {
        return Vec::new();
    };
    let (width, height) = (source.width(), source.height());
    profiles
        .iter()
        .filter_map(|(name, profile)| {
            let (w, h) = profile.target(width, height)?;
            let resized = source.resize_exact(w, h, FilterType::CatmullRom);
            let (format, bytes) = encode(&resized, profile)?;
            Some(Rendered {
                name: name.clone(),
                format,
                width: w,
                height: h,
                bytes,
            })
        })
        .collect()
}

fn decode(bytes: &[u8]) -> Option<DynamicImage> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    reader
        .decode()
        .inspect_err(|e| tracing::debug!(error = %e, "media.variant_decode_failed"))
        .ok()
}

/// The variant in the profile's format, or in PNG when that format cannot encode it (as
/// PHP falls back when GD cannot).
fn encode(
    image: &DynamicImage,
    profile: &ConversionProfile,
) -> Option<(ConversionFormat, Vec<u8>)> {
    let wanted = profile.format;
    encode_as(image, wanted, profile.quality)
        .map(|bytes| (wanted, bytes))
        .or_else(|| {
            encode_as(image, ConversionFormat::Png, None).map(|b| (ConversionFormat::Png, b))
        })
}

fn encode_as(
    image: &DynamicImage,
    format: ConversionFormat,
    quality: Option<u8>,
) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let pixels = if image.color().has_alpha() && format != ConversionFormat::Jpeg {
        DynamicImage::ImageRgba8(image.to_rgba8())
    } else {
        DynamicImage::ImageRgb8(image.to_rgb8())
    };
    let written = match format {
        ConversionFormat::Webp => pixels.write_with_encoder(WebPEncoder::new_lossless(&mut out)),
        ConversionFormat::Jpeg => pixels.write_with_encoder(JpegEncoder::new_with_quality(
            &mut out,
            quality.unwrap_or(82),
        )),
        ConversionFormat::Png => pixels.write_with_encoder(PngEncoder::new(&mut out)),
    };
    written
        .inspect_err(|e| tracing::warn!(?format, error = %e, "media.variant_encode_failed"))
        .ok()
        .map(|()| out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::panel::InMemoryDisk;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        DynamicImage::new_rgb8(width, height)
            .write_with_encoder(PngEncoder::new(&mut out))
            .expect("png");
        out
    }

    #[test]
    fn a_profile_fits_inside_its_box_and_never_upscales() {
        assert_eq!(
            ConversionProfile::fit(320, 320).target(1000, 500),
            Some((320, 160))
        );
        assert_eq!(
            ConversionProfile::fit(320, 320).target(100, 50),
            Some((100, 50))
        );
        assert_eq!(
            ConversionProfile::width(640).target(1280, 2000),
            Some((640, 1000))
        );
        assert_eq!(
            ConversionProfile::width(640).target(640, 2000),
            None,
            "no narrower"
        );
    }

    #[tokio::test]
    async fn variants_are_stored_next_to_the_original_in_profile_order() {
        let disk = InMemoryDisk::new();
        let sizes = generate(
            &disk,
            "tbtop-media/abc.png",
            &png(1200, 600),
            &default_profiles(),
        )
        .await
        .expect("variants");

        assert_eq!(sizes.keys().collect::<Vec<_>>(), ["thumb", "sm", "md"]);
        let thumb = &sizes["thumb"];
        assert_eq!(
            (
                thumb.path.as_str(),
                thumb.width,
                thumb.height,
                thumb.mime.as_str()
            ),
            ("tbtop-media/abc-thumb.webp", 320, 160, "image/webp")
        );
        let stored = disk.get(&thumb.path).await.expect("read").expect("file");
        assert_eq!(
            image::guess_format(&stored).ok(),
            Some(image::ImageFormat::WebP)
        );
        assert_eq!((sizes["md"].width, sizes["md"].height), (1024, 512));
    }

    #[tokio::test]
    async fn a_jpeg_profile_and_a_file_that_is_not_an_image() {
        let disk = InMemoryDisk::new();
        let profiles = IndexMap::from([(
            "og".to_string(),
            ConversionProfile::fit(100, 100)
                .format(ConversionFormat::Jpeg)
                .quality(70),
        )]);
        let sizes = generate(&disk, "a/b.png", &png(400, 200), &profiles)
            .await
            .expect("variants");
        assert_eq!(sizes["og"].path, "a/b-og.jpg");
        assert_eq!(sizes["og"].mime, "image/jpeg");

        let none = generate(&disk, "a/c.pdf", b"%PDF-1.7", &profiles)
            .await
            .expect("no variants");
        assert!(none.is_empty());
        let broken = generate(&disk, "a/d.png", b"\x89PNG\r\n\x1a\nbroken", &profiles)
            .await
            .expect("no variants");
        assert!(broken.is_empty());
    }
}
