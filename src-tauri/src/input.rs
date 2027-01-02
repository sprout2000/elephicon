//! Reads the supported image files.

use std::fs;
use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageReader};

use crate::png2icons::Image;
use crate::svg;

/// The extensions shown in the file dialog.
pub const EXTENSIONS: &[&str] = &["png", "svg", "webp", "jpg", "jpeg"];

/// Reads an image file. The extension decides on the format.
pub fn read(path: &Path) -> Result<Image, String> {
    let mime = mime_guess::from_path(path).first();
    let decode = match mime.as_ref().map(|mime| mime.essence_str()) {
        Some("image/png") => |input: &[u8], _: &Path| Image::decode_png(input),
        Some("image/svg+xml") => |input: &[u8], path: &Path| svg::render(input, path.parent()),
        Some("image/jpeg" | "image/webp") => |input: &[u8], _: &Path| decode_photo(input),
        format => {
            let format = format.unwrap_or("Unknown");
            return Err(format!("Unsupported format: {format}"));
        }
    };

    decode(&fs::read(path).map_err(|e| e.to_string())?, path)
}

/// Decodes a JPEG or WebP image and rotates it as its EXIF data demands.
fn decode_photo(input: &[u8]) -> Result<Image, String> {
    let decode = || {
        let reader = ImageReader::new(Cursor::new(input)).with_guessed_format()?;
        let mut decoder = reader.into_decoder()?;
        // Invalid EXIF data must not make the image unusable.
        let orientation = decoder.orientation().ok();
        let mut image = DynamicImage::from_decoder(decoder)?;
        if let Some(orientation) = orientation {
            image.apply_orientation(orientation);
        }
        image::ImageResult::Ok(image.into_rgba8())
    };
    let image = decode().map_err(|e| e.to_string())?;

    Ok(Image {
        width: image.width() as usize,
        height: image.height() as usize,
        data: image.into_raw(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::{jpeg::JpegEncoder, webp::WebPEncoder};
    use image::{ExtendedColorType, ImageEncoder};

    #[test]
    fn webp_keeps_transparency() {
        let pixels = [255, 0, 0, 255, 0, 0, 255, 100];
        let mut webp = Vec::new();
        WebPEncoder::new_lossless(&mut webp)
            .write_image(&pixels, 2, 1, ExtendedColorType::Rgba8)
            .unwrap();

        let image = decode_photo(&webp).unwrap();
        assert_eq!((image.width, image.height), (2, 1));
        assert_eq!(image.data, pixels);
    }

    #[test]
    fn jpeg_is_rotated() {
        // A TIFF header and one entry: orientation (0x112) = 6, rotate by 90 degrees
        let exif = b"MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        // The left half is white, the right half is black.
        let pixels: Vec<u8> = (0..32 * 16)
            .map(|i| if i % 32 < 16 { 255 } else { 0 })
            .collect();
        let mut jpeg = Vec::new();
        let mut encoder = JpegEncoder::new(&mut jpeg);
        encoder.set_exif_metadata(exif.to_vec()).unwrap();
        encoder
            .write_image(&pixels, 32, 16, ExtendedColorType::L8)
            .unwrap();

        let image = decode_photo(&jpeg).unwrap();
        assert_eq!((image.width, image.height), (16, 32));
        // White is at the top now.
        assert!(image.data[0] > 200);
        assert!(image.data[image.data.len() - 4] < 50);
        assert!(image.data.iter().skip(3).step_by(4).all(|&a| a == 255));
    }

    #[test]
    fn unsupported_files_are_errors() {
        let error = |path: &str| read(Path::new(path)).err().unwrap();
        assert_eq!(error("a.gif"), "Unsupported format: image/gif");
        assert_eq!(error("a"), "Unsupported format: Unknown");
        assert!(decode_photo(b"not an image").is_err());
    }
}
