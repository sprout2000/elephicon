//! Reads the supported image files.

use std::fs;
use std::io::Cursor;
use std::path::Path;

use icns::{Encoding, IconFamily, IconType, PixelFormat};
use image::{DynamicImage, ImageDecoder, ImageReader};

use crate::png2icons::Image;
use crate::svg;

/// The extensions shown in the file dialog.
pub const EXTENSIONS: &[&str] = &["png", "svg", "webp", "jpg", "jpeg", "ico", "icns"];

/// Whether an icon file must be converted to ICO (`true`) or ICNS (`false`),
/// which is always the other format. Other files can be converted to both.
pub fn icon_target(path: &Path) -> Option<bool> {
    let extension = path.extension()?;
    if extension.eq_ignore_ascii_case("ico") {
        Some(false)
    } else if extension.eq_ignore_ascii_case("icns") {
        Some(true)
    } else {
        None
    }
}

/// Reads an image file. The extension decides on the format.
pub fn read(path: &Path) -> Result<Image, String> {
    let mime = mime_guess::from_path(path).first();
    let decode = match mime.as_ref().map(|mime| mime.essence_str()) {
        // ICNS files have no registered MIME type.
        _ if icon_target(path) == Some(true) => |input: &[u8], _: &Path| decode_icns(input),
        _ if icon_target(path) == Some(false) => |input: &[u8], _: &Path| decode_ico(input),
        Some("image/png") => |input: &[u8], _: &Path| Image::decode_png(input),
        Some("image/svg+xml") => |input: &[u8], path: &Path| svg::render(input, path.parent()),
        Some("image/jpeg" | "image/webp") => |input: &[u8], _: &Path| decode(input),
        format => {
            let format = format.unwrap_or("Unknown");
            return Err(format!("Unsupported format: {format}"));
        }
    };

    decode(&fs::read(path).map_err(|e| e.to_string())?, path)
}

/// Decodes the largest image of an ICO file.
fn decode_ico(input: &[u8]) -> Result<Image, String> {
    const INVALID: &str = "Invalid ICO file";
    let u16_at = |data: &[u8], i: usize| u16::from_le_bytes([data[i], data[i + 1]]);

    let (header, rest) = input.split_at_checked(6).ok_or(INVALID)?;
    if header[..4] != [0, 0, 1, 0] {
        return Err(INVALID.into());
    }
    let count = u16_at(header, 4) as usize;
    let largest = rest
        .as_chunks::<16>()
        .0
        .iter()
        .take(count)
        .max_by_key(|entry| {
            // 0 means 256 pixels.
            let edge = |byte: u8| if byte == 0 { 256 } else { byte as u32 };
            (edge(entry[0]) * edge(entry[1]), u16_at(&entry[..], 6))
        })
        .ok_or(INVALID)?;

    // The decoder prefers the color depth to the size, but the depth is often
    // missing. So it only gets to know the largest image.
    let mut single = input.to_vec();
    single[4..6].copy_from_slice(&1u16.to_le_bytes());
    single[6..22].copy_from_slice(largest);
    decode(&single)
}

/// Decodes the largest image of an ICNS file.
fn decode_icns(input: &[u8]) -> Result<Image, String> {
    let family = IconFamily::read(input).map_err(|e| e.to_string())?;
    let mut types = family.available_icons();
    types.sort_by_key(|icon_type: &IconType| {
        let colors = match icon_type.encoding() {
            Encoding::JP2PNG | Encoding::ARGB | Encoding::RLE24 => 2,
            Encoding::Palette8 => 1,
            _ => 0,
        };
        (icon_type.pixel_width(), colors)
    });

    // Skips images that can't be decoded.
    let image = types
        .into_iter()
        .rev()
        .find_map(|icon_type| family.get_icon_with_type(icon_type).ok())
        .ok_or("The ICNS file has no supported image")?
        .convert_to(PixelFormat::RGBA);

    Ok(Image {
        width: image.width() as usize,
        height: image.height() as usize,
        data: image.into_data().into_vec(),
    })
}

/// Decodes an image and rotates it as its EXIF data demands.
fn decode(input: &[u8]) -> Result<Image, String> {
    let rotated = || {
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
    let image = rotated().map_err(|e| e.to_string())?;

    Ok(Image {
        width: image.width() as usize,
        height: image.height() as usize,
        data: image.into_raw(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::png2icons::{create_icns, create_ico, Quality};
    use image::codecs::{jpeg::JpegEncoder, webp::WebPEncoder};
    use image::{ExtendedColorType, ImageEncoder};

    #[test]
    fn webp_keeps_transparency() {
        let pixels = [255, 0, 0, 255, 0, 0, 255, 100];
        let mut webp = Vec::new();
        WebPEncoder::new_lossless(&mut webp)
            .write_image(&pixels, 2, 1, ExtendedColorType::Rgba8)
            .unwrap();

        let image = decode(&webp).unwrap();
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

        let image = decode(&jpeg).unwrap();
        assert_eq!((image.width, image.height), (16, 32));
        // White is at the top now.
        assert!(image.data[0] > 200);
        assert!(image.data[image.data.len() - 4] < 50);
        assert!(image.data.iter().skip(3).step_by(4).all(|&a| a == 255));
    }

    fn gradient(edge: usize) -> Image {
        Image {
            width: edge,
            height: edge,
            data: (0..edge * edge * 4).map(|i| (i % 251) as u8).collect(),
        }
    }

    #[test]
    fn largest_image_of_ico_is_used() {
        let image = gradient(256);
        let mut ico = create_ico(image.clone(), Quality::Bezier, true).unwrap();
        assert!(decode_ico(&ico).unwrap().data == image.data);

        // Many files don't have the color depth of the PNG.
        ico[6 + 6] = 0;
        assert!(decode_ico(&ico).unwrap().data == image.data);
    }

    #[test]
    fn largest_image_of_icns_is_used() {
        let image = gradient(1024);
        let icns = create_icns(image.clone(), Quality::Bezier).unwrap();
        assert!(decode_icns(&icns).unwrap().data == image.data);
    }

    #[test]
    fn invalid_icons_are_errors() {
        for input in [
            &b""[..],
            b"\0\0\x01\0\x01\0",
            b"\0\0\x01\0\0\0",
            b"icns\0\0\0\x08",
            b"not an icon at all.....",
        ] {
            assert!(decode_ico(input).is_err());
            assert!(decode_icns(input).is_err());
        }
    }

    #[test]
    fn icons_are_converted_to_the_other_format() {
        assert_eq!(icon_target(Path::new("a.ICO")), Some(false));
        assert_eq!(icon_target(Path::new("a.icns")), Some(true));
        assert_eq!(icon_target(Path::new("a.png")), None);
    }

    #[test]
    fn unsupported_files_are_errors() {
        let error = |path: &str| read(Path::new(path)).err().unwrap();
        assert_eq!(error("a.gif"), "Unsupported format: image/gif");
        assert_eq!(error("a"), "Unsupported format: Unknown");
        assert!(decode(b"not an image").is_err());
    }
}
