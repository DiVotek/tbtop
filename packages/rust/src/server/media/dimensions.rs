//! An image's pixel size read from its header: PNG, GIF, JPEG and WebP. Anything else, or
//! a header cut short, has none. A JPEG whose EXIF orientation turns it a quarter reports
//! its displayed size, sides swapped.

pub(crate) fn of(bytes: &[u8]) -> Option<(u32, u32)> {
    let size = stored(bytes)?;
    Some(if matches!(exif_orientation(bytes), 5..=8) {
        (size.1, size.0)
    } else {
        size
    })
}

/// A JPEG's EXIF orientation (tag 0x0112): 1 (upright) unless the JPEG's EXIF says
/// otherwise. Phones store a portrait photo as landscape pixels plus this tag.
pub(crate) fn exif_orientation(b: &[u8]) -> u8 {
    if !b.starts_with(&[0xFF, 0xD8]) {
        return 1;
    }
    let mut at = 2;
    while at + 4 <= b.len() && b[at] == 0xFF {
        let marker = b[at + 1];
        let Some(length) = be16(b, at + 2).map(usize::from) else {
            return 1;
        };
        if marker == 0xDA || length < 2 {
            return 1;
        }
        if marker == 0xE1 && b.get(at + 4..at + 10) == Some(b"Exif\0\0".as_slice()) {
            let end = (at + 2 + length).min(b.len());
            return b.get(at + 10..end).map_or(1, tiff_orientation);
        }
        at += 2 + length;
    }
    1
}

fn tiff_orientation(tiff: &[u8]) -> u8 {
    let little = match tiff.get(0..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return 1,
    };
    let read16 = |at: usize| {
        if little {
            le16(tiff, at)
        } else {
            be16(tiff, at)
        }
    };
    let read32 = |at: usize| -> Option<usize> {
        let s: [u8; 4] = tiff.get(at..at + 4)?.try_into().ok()?;
        let v = if little {
            u32::from_le_bytes(s)
        } else {
            u32::from_be_bytes(s)
        };
        usize::try_from(v).ok()
    };
    let Some(ifd) = read32(4) else { return 1 };
    let count = read16(ifd).map_or(0, usize::from);
    (0..count)
        .map(|i| ifd + 2 + i * 12)
        .find(|&entry| read16(entry) == Some(0x0112))
        .and_then(|entry| read16(entry + 8))
        .and_then(|v| u8::try_from(v).ok())
        .filter(|v| (1..=8).contains(v))
        .unwrap_or(1)
}

fn stored(bytes: &[u8]) -> Option<(u32, u32)> {
    let size = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some((be32(bytes, 16)?, be32(bytes, 20)?))
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some((u32::from(le16(bytes, 6)?), u32::from(le16(bytes, 8)?)))
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        jpeg(bytes)
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        webp(bytes)
    } else {
        None
    };
    size.filter(|(w, h)| *w > 0 && *h > 0)
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn le16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn le24(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at + 3)?;
    Some(u32::from(s[0]) | u32::from(s[1]) << 8 | u32::from(s[2]) << 16)
}

/// The first start-of-frame marker's size.
fn jpeg(b: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    while at + 4 <= b.len() {
        if b[at] != 0xFF {
            return None;
        }
        let marker = b[at + 1];
        let length = usize::from(be16(b, at + 2)?);
        let frame = matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if frame {
            return Some((u32::from(be16(b, at + 7)?), u32::from(be16(b, at + 5)?)));
        }
        at += 2 + length;
    }
    None
}

fn webp(b: &[u8]) -> Option<(u32, u32)> {
    match b.get(12..16)? {
        b"VP8X" => Some((le24(b, 24)? + 1, le24(b, 27)? + 1)),
        b"VP8L" => {
            let bits = u32::from_le_bytes(b.get(21..25)?.try_into().ok()?);
            Some(((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1))
        }
        b"VP8 " => Some((
            u32::from(le16(b, 26)? & 0x3FFF),
            u32::from(le16(b, 28)? & 0x3FFF),
        )),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{exif_orientation, of};

    /// `jpeg` with an EXIF APP1 segment carrying just the orientation tag (little endian).
    pub(crate) fn with_orientation(jpeg: &[u8], orientation: u16) -> Vec<u8> {
        with_orientation_in(jpeg, orientation, false)
    }

    fn with_orientation_in(jpeg: &[u8], orientation: u16, big_endian: bool) -> Vec<u8> {
        let u16b = |v: u16| {
            if big_endian {
                v.to_be_bytes()
            } else {
                v.to_le_bytes()
            }
        };
        let u32b = |v: u32| {
            if big_endian {
                v.to_be_bytes()
            } else {
                v.to_le_bytes()
            }
        };
        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend(if big_endian { b"MM" } else { b"II" });
        app1.extend(u16b(42));
        app1.extend(u32b(8));
        app1.extend(u16b(1));
        app1.extend(u16b(0x0112));
        app1.extend(u16b(3));
        app1.extend(u32b(1));
        app1.extend(u16b(orientation));
        app1.extend(u16b(0));
        app1.extend(u32b(0));
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
        out.extend(u16::try_from(app1.len() + 2).expect("short").to_be_bytes());
        out.extend(app1);
        out.extend(&jpeg[2..]);
        out
    }

    #[test]
    fn reads_the_exif_orientation_in_either_byte_order_and_swaps_the_sides() {
        // SOI + a baseline SOF0 for a 40x20 frame.
        let jpeg = [
            0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0x14, 0x00, 0x28, 0x03,
        ];
        assert_eq!(exif_orientation(&with_orientation(&jpeg, 6)), 6);
        assert_eq!(exif_orientation(&with_orientation_in(&jpeg, 3, true)), 3);
        assert_eq!(exif_orientation(&with_orientation(&jpeg, 42)), 1);
        assert_eq!(exif_orientation(b"\x89PNG\r\n\x1a\n"), 1);
        assert_eq!(exif_orientation(&[0xFF, 0xD8, 0xFF, 0xE1, 0x00]), 1);
        assert_eq!(of(&jpeg), Some((40, 20)));
        assert_eq!(of(&with_orientation(&jpeg, 6)), Some((20, 40)));
        assert_eq!(of(&with_orientation(&jpeg, 3)), Some((40, 20)));
    }

    #[test]
    fn reads_png_gif_and_jpeg_headers() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend(640u32.to_be_bytes());
        png.extend(480u32.to_be_bytes());
        assert_eq!(of(&png), Some((640, 480)));

        let gif = [b"GIF89a".as_slice(), &[0x20, 0x00, 0x10, 0x00]].concat();
        assert_eq!(of(&gif), Some((32, 16)));

        // SOI, an APP0 segment of length 4, then SOF0: precision, height 300, width 400.
        let jpeg = [
            0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x01,
            0x2C, 0x01, 0x90,
        ];
        assert_eq!(of(&jpeg), Some((400, 300)));

        assert_eq!(of(b"%PDF-1.7"), None);
        assert_eq!(of(&png[..18]), None);
    }
}
