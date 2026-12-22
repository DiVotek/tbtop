//! Resized image variants (PHP `ConversionProfile` + `ImageSizes`): each profile scales a
//! raster upload to fit inside its box, or crops it to cover the box, never up, and stores
//! it next to the original as `{dir}/{stem}-{profile}.{ext}`. A JPEG is turned upright by
//! its EXIF orientation first.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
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
/// let card = ConversionProfile::cover(400, 400);
/// let hero = ConversionProfile::width(1600).format(ConversionFormat::Jpeg).quality(85);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct ConversionProfile {
    max_width: u32,
    max_height: Option<u32>,
    format: ConversionFormat,
    quality: Option<u8>,
    cover: bool,
}

/// How a profile makes its variant from a `width` x `height` original.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Plan {
    /// The region of the original to use: `(x, y, width, height)`.
    crop: (u32, u32, u32, u32),
    /// The variant's size.
    size: (u32, u32),
}

impl ConversionProfile {
    /// Scales to fit inside `max_width` x `max_height` (PHP `[w, h]`).
    pub fn fit(max_width: u32, max_height: u32) -> Self {
        Self {
            max_width: max_width.max(1),
            max_height: Some(max_height.max(1)),
            format: ConversionFormat::default(),
            quality: None,
            cover: false,
        }
    }

    /// Fills `width` x `height` exactly (PHP `'fit' => 'cover'`, Go `FitCover`): the
    /// largest centred region with the box's ratio, scaled down to the box. Never upscaled:
    /// an image smaller than the box is cropped to the box's ratio at its own size.
    pub fn cover(width: u32, height: u32) -> Self {
        Self {
            cover: true,
            ..Self::fit(width, height)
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
            cover: false,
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

    /// How to make the variant of a `width` x `height` original, or `None` when a
    /// responsive profile would not make it narrower.
    fn plan(&self, width: u32, height: u32) -> Option<Plan> {
        match self.max_height {
            Some(box_height) if self.cover => {
                Some(cover_plan(width, height, self.max_width, box_height))
            }
            _ => self.target(width, height).map(|size| Plan {
                crop: (0, 0, width, height),
                size,
            }),
        }
    }

    /// The fit-inside size for a `width` x `height` original, or `None` when a responsive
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

/// The largest centred region with the box's ratio, scaled down to the box (never up).
fn cover_plan(width: u32, height: u32, box_width: u32, box_height: u32) -> Plan {
    let ratio =
        |n: u32, num: u32, den: u32| (u64::from(n) * u64::from(num) / u64::from(den)) as u32;
    let (mut crop_w, mut crop_h) = (width, ratio(width, box_height, box_width));
    if crop_h > height {
        (crop_w, crop_h) = (ratio(height, box_width, box_height), height);
    }
    let (crop_w, crop_h) = (crop_w.max(1), crop_h.max(1));
    let size = if crop_w > box_width {
        (box_width, box_height)
    } else {
        (crop_w, box_height.min(crop_h))
    };
    Plan {
        crop: ((width - crop_w) / 2, (height - crop_h) / 2, crop_w, crop_h),
        size,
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
    if profiles.is_empty() {
        return Ok(IndexMap::new());
    }
    Ok(generate_decodable(disk, path, bytes, profiles)
        .await?
        .unwrap_or_default())
}

/// [`generate`], but `None` (and nothing written) when the file is not a decodable raster
/// image, so a caller can tell "no variants apply" from "no image to make them from".
pub(crate) async fn generate_decodable(
    disk: &dyn Disk,
    path: &str,
    bytes: &[u8],
    profiles: &IndexMap<String, ConversionProfile>,
) -> Result<Option<IndexMap<String, StoredVariant>>, StorageError> {
    if image::guess_format(bytes).is_err() {
        return Ok(None);
    }
    let (source, profiles) = (bytes.to_vec(), profiles.clone());
    let Some(rendered) = tokio::task::spawn_blocking(move || render(&source, &profiles))
        .await
        .map_err(|e| StorageError::Backend(e.into()))?
    else {
        return Ok(None);
    };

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
    Ok(Some(stored))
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

/// The variants of a decodable image; `None` when the bytes do not decode.
fn render(bytes: &[u8], profiles: &IndexMap<String, ConversionProfile>) -> Option<Vec<Rendered>> {
    let source = decode(bytes)?;
    let (width, height) = (source.width(), source.height());
    let rendered = profiles
        .iter()
        .filter_map(|(name, profile)| {
            let plan = profile.plan(width, height)?;
            let (x, y, crop_w, crop_h) = plan.crop;
            let (w, h) = plan.size;
            let region = if (crop_w, crop_h) == (width, height) {
                source.clone()
            } else {
                source.crop_imm(x, y, crop_w, crop_h)
            };
            let resized = region.resize_exact(w, h, FilterType::CatmullRom);
            let (format, bytes) = encode(&resized, profile)?;
            Some(Rendered {
                name: name.clone(),
                format,
                width: w,
                height: h,
                bytes,
            })
        })
        .collect();
    Some(rendered)
}

/// The decoded image, turned upright by its EXIF orientation.
fn decode(bytes: &[u8]) -> Option<DynamicImage> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut image = reader
        .decode()
        .inspect_err(|e| tracing::debug!(error = %e, "media.variant_decode_failed"))
        .ok()?;
    if let Some(orientation) = Orientation::from_exif(super::dimensions::exif_orientation(bytes)) {
        image.apply_orientation(orientation);
    }
    Some(image)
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

    #[test]
    fn a_cover_profile_crops_around_the_centre_and_never_upscales() {
        let card = ConversionProfile::cover(400, 400);
        assert_eq!(
            card.plan(1200, 600),
            Some(Plan {
                crop: (300, 0, 600, 600),
                size: (400, 400)
            })
        );
        assert_eq!(
            card.plan(300, 150),
            Some(Plan {
                crop: (75, 0, 150, 150),
                size: (150, 150)
            }),
            "smaller than the box: cropped to its ratio, not upscaled"
        );
        assert_eq!(
            ConversionProfile::cover(400, 300).plan(1000, 2000),
            Some(Plan {
                crop: (0, 625, 1000, 750),
                size: (400, 300)
            })
        );
    }

    #[test]
    fn a_cover_variant_keeps_only_the_centre() {
        // 120x60: red left quarter, green middle half, blue right quarter.
        let stripes = image::RgbImage::from_fn(120, 60, |x, _| match x {
            0..30 => image::Rgb([255, 0, 0]),
            90.. => image::Rgb([0, 0, 255]),
            _ => image::Rgb([0, 255, 0]),
        });
        let mut bytes = Vec::new();
        DynamicImage::ImageRgb8(stripes)
            .write_with_encoder(PngEncoder::new(&mut bytes))
            .expect("png");
        let profiles = IndexMap::from([(
            "square".to_string(),
            ConversionProfile::cover(40, 40).format(ConversionFormat::Png),
        )]);

        let [square] = render(&bytes, &profiles)
            .expect("decodes")
            .try_into()
            .ok()
            .expect("one variant");
        assert_eq!((square.width, square.height), (40, 40));
        let pixels = image::load_from_memory(&square.bytes)
            .expect("decode")
            .to_rgb8();
        for (x, y) in [(0, 0), (39, 0), (0, 39), (39, 39), (20, 20)] {
            assert_eq!(pixels.get_pixel(x, y).0, [0, 255, 0], "pixel ({x}, {y})");
        }
    }

    #[test]
    fn a_jpeg_is_turned_upright_by_its_exif_orientation() {
        // Stored sideways (orientation 6, turn 90 degrees clockwise): left half red, right half blue.
        let sideways = image::RgbImage::from_fn(40, 20, |x, _| {
            image::Rgb(if x < 20 { [255, 0, 0] } else { [0, 0, 255] })
        });
        let mut jpeg = Vec::new();
        DynamicImage::ImageRgb8(sideways)
            .write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, 95))
            .expect("jpeg");
        let bytes = super::super::dimensions::tests::with_orientation(&jpeg, 6);
        let profiles = IndexMap::from([(
            "thumb".to_string(),
            ConversionProfile::fit(100, 100).format(ConversionFormat::Png),
        )]);

        let [thumb] = render(&bytes, &profiles)
            .expect("decodes")
            .try_into()
            .ok()
            .expect("one variant");
        assert_eq!((thumb.width, thumb.height), (20, 40));
        let pixels = image::load_from_memory(&thumb.bytes)
            .expect("decode")
            .to_rgb8();
        let [r, _, b] = pixels.get_pixel(10, 5).0;
        assert!(r > 200 && b < 60, "top is red");
        let [r, _, b] = pixels.get_pixel(10, 34).0;
        assert!(b > 200 && r < 60, "bottom is blue");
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
