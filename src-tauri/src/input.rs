//! Reads the supported image files.

use std::fs::File;
use std::io::{Cursor, Read};
use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageReader};

use crate::raster::Image;
#[cfg(not(test))]
use crate::sandbox::decode_in_sandbox;
use crate::svg;

/// The extensions shown in the file dialog.
pub const EXTENSIONS: &[&str] = &["png", "svg", "webp", "jpg", "jpeg"];

const UNSUPPORTED: &str = "Unsupported format";

/// The number of bytes that are read to find out the format.
const HEAD: u64 = 1024;

/// The size of the largest file.
const MAX_SIZE: u64 = 256 << 20;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Format {
    Png,
    Svg,
    WebP,
    Jpeg,
}

impl Format {
    /// Finds out the format from the first bytes of a file, because the
    /// extension can be wrong.
    fn detect(head: &[u8]) -> Option<Self> {
        match head {
            [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', ..] => Some(Self::Png),
            [0xff, 0xd8, 0xff, ..] => Some(Self::Jpeg),
            [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some(Self::WebP),
            // SVG files can be compressed.
            [0x1f, 0x8b, ..] => Some(Self::Svg),
            // The parser rejects other XML files.
            _ => head
                .strip_prefix(b"\xef\xbb\xbf")
                .unwrap_or(head)
                .trim_ascii_start()
                .starts_with(b"<")
                .then_some(Self::Svg),
        }
    }
}

/// The only format, ICO (`true`) or ICNS (`false`), that a file with the
/// extension of an icon can be converted to. Otherwise, a PNG file named
/// `a.ico` would be overwritten.
pub fn forced_target(path: &Path) -> Option<bool> {
    let extension = path.extension()?;
    if extension.eq_ignore_ascii_case("ico") {
        Some(false)
    } else if extension.eq_ignore_ascii_case("icns") {
        Some(true)
    } else {
        None
    }
}

/// Reads an image file. The content decides on the format.
pub fn read(path: &Path) -> Result<Image, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut input = Vec::new();
    // Other files, which can be huge, are not read to the end.
    file.by_ref()
        .take(HEAD)
        .read_to_end(&mut input)
        .map_err(|e| e.to_string())?;
    Format::detect(&input).ok_or(UNSUPPORTED)?;
    if file.metadata().map_err(|e| e.to_string())?.len() > MAX_SIZE {
        return Err("The file is too large".into());
    }
    file.read_to_end(&mut input).map_err(|e| e.to_string())?;

    decode_in_sandbox(input)
}

/// The sandbox needs the app, which is tested in `tests/sandbox.rs`.
#[cfg(test)]
fn decode_in_sandbox(input: Vec<u8>) -> Result<Image, String> {
    decode(&input)
}

/// Decodes an image file.
///
/// It can take any amount of memory and time, so the app must not call it
/// outside of the sandbox.
pub fn decode(input: &[u8]) -> Result<Image, String> {
    match Format::detect(input).ok_or(UNSUPPORTED)? {
        Format::Png => Image::decode_png(input),
        Format::Svg => svg::render(input),
        Format::WebP | Format::Jpeg => decode_and_rotate(input),
    }
}

/// Decodes an image and rotates it as its EXIF data demands.
fn decode_and_rotate(input: &[u8]) -> Result<Image, String> {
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
    use image::codecs::{jpeg::JpegEncoder, webp::WebPEncoder};
    use image::{ExtendedColorType, ImageEncoder, ImageFormat};
    use std::fs;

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

    #[test]
    fn input_files_are_not_overwritten() {
        assert_eq!(forced_target(Path::new("a.ICO")), Some(false));
        assert_eq!(forced_target(Path::new("a.icns")), Some(true));
        assert_eq!(forced_target(Path::new("a.png")), None);
        assert_eq!(forced_target(Path::new("a")), None);
    }

    /// Writes a file to a directory of its own and reads it.
    fn write_and_read(test: &str, name: &str, data: &[u8]) -> Result<Image, String> {
        let dir = std::env::temp_dir().join(format!("elephicon-{test}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        fs::write(&path, data).unwrap();
        let result = read(&path);
        fs::remove_dir_all(&dir).unwrap();
        result
    }

    #[test]
    fn wrong_extensions_are_ignored() {
        let encode = |format| {
            let mut output = Cursor::new(Vec::new());
            DynamicImage::new_rgb8(32, 32)
                .write_to(&mut output, format)
                .unwrap();
            output.into_inner()
        };
        let svg = b"\xef\xbb\xbf\n<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 9 9'/>";
        let files = [
            (Format::Png, Image::new(32, 32).encode_png().unwrap()),
            (Format::Jpeg, encode(ImageFormat::Jpeg)),
            (Format::WebP, encode(ImageFormat::WebP)),
            (Format::Svg, svg.to_vec()),
        ];

        for (format, data) in files {
            for extension in EXTENSIONS.iter().chain(&["ico", "icns", "txt"]) {
                let result = write_and_read("wrong", &format!("a.{extension}"), &data);
                assert!(result.is_ok(), "{format:?} as {extension}");
            }
        }
    }

    #[test]
    fn unsupported_files_are_errors() {
        let error = |data: &[u8]| write_and_read("unsupported", "a.png", data).err().unwrap();
        for data in [
            &b""[..],
            b"GIF89a",
            b"\0\0\x01\0",
            b"icns",
            b"MZ\x90\0",
            b"text",
        ] {
            assert_eq!(error(data), "Unsupported format");
        }
        // Only the first bytes are valid.
        for data in [
            &b"\x89PNG\r\n\x1a\n"[..],
            b"\xff\xd8\xff",
            b"RIFF\0\0\0\0WEBP",
            b"\x1f\x8b",
            b"<html></html>",
        ] {
            error(data);
        }
        assert!(read(Path::new("missing.png")).is_err());
    }
}
