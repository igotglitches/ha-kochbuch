//! Photos: any image -> upright RGB JPEG of a limited size.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::error::{LimitError, LimitErrorKind};
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageError, ImageReader, Limits, RgbImage};

// a 48 MP phone photo is 8064 x 6048 and 150 MB decoded
const MAX_SIDE: u32 = 12_000;
const MAX_DECODED_BYTES: u64 = 256 * 1024 * 1024;

pub const NOT_AN_IMAGE: &str = "Die Datei ist kein lesbares Bild.";

/// Decode any supported image and turn it upright (EXIF orientation).
pub fn decode_upright(data: &[u8]) -> Result<RgbImage, &'static str> {
    let decode = || -> image::ImageResult<DynamicImage> {
        let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format()?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(MAX_SIDE);
        limits.max_image_height = Some(MAX_SIDE);
        reader.limits(limits);
        let mut decoder = reader.into_decoder()?;
        let (width, height) = decoder.dimensions();
        // checked by hand: not every decoder enforces the limits on this path
        if width.max(height) > MAX_SIDE || decoder.total_bytes() > MAX_DECODED_BYTES {
            return Err(ImageError::Limits(LimitError::from_kind(LimitErrorKind::DimensionError)));
        }
        let orientation = decoder.orientation()?;
        let mut img = DynamicImage::from_decoder(decoder)?;
        img.apply_orientation(orientation);
        Ok(img)
    };
    decode().map(|img| img.to_rgb8()).map_err(|_| NOT_AN_IMAGE)
}

/// Shrink (never enlarge) so that the longest side is at most `max_size`, keeping the aspect ratio.
pub fn thumbnail(img: &RgbImage, max_size: u32) -> RgbImage {
    let (w, h) = img.dimensions();
    if w <= max_size && h <= max_size {
        return img.clone();
    }
    let scale = f64::from(max_size) / f64::from(w.max(h));
    let size = |side: u32| ((f64::from(side) * scale).round() as u32).clamp(1, max_size);
    image::imageops::resize(img, size(w), size(h), FilterType::CatmullRom)
}

pub fn encode_jpeg(img: &RgbImage, quality: u8) -> Vec<u8> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, quality).encode_image(img).expect("encoding into memory");
    out
}

/// Any image -> upright RGB JPEG, longest side at most `max_size`.
pub fn normalize_jpeg(data: &[u8], max_size: u32) -> Result<Vec<u8>, &'static str> {
    Ok(encode_jpeg(&thumbnail(&decode_upright(data)?, max_size), 85))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrinks_and_keeps_aspect() {
        let png = {
            let mut buf = Vec::new();
            RgbImage::new(3000, 2000).write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png).unwrap();
            buf
        };
        let jpeg = normalize_jpeg(&png, 1600).unwrap();
        let back = decode_upright(&jpeg).unwrap();
        assert_eq!(back.dimensions(), (1600, 1067));
        assert_eq!(thumbnail(&back, 2000).dimensions(), (1600, 1067)); // never enlarged
        assert_eq!(normalize_jpeg(b"nope", 10), Err(NOT_AN_IMAGE));
        let mut wide = Vec::new();
        RgbImage::new(MAX_SIDE + 1, 1).write_to(&mut Cursor::new(&mut wide), image::ImageFormat::Png).unwrap();
        assert_eq!(normalize_jpeg(&wide, 10), Err(NOT_AN_IMAGE));
    }
}
