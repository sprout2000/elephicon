//! Creates ICO and ICNS files from a PNG file.
//!
//! This is a port of png2icons (https://github.com/idesis-gmbh/png2icons),
//! MIT (c) 2018 idesis GmbH. It keeps the resampling algorithms and the layout
//! of the created files, so that the icons have the same pixels.

#![allow(clippy::chunks_exact_to_as_chunks)]

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::Cursor;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Quality {
    NearestNeighbor,
    Bicubic,
    Bezier,
}

/// An RGBA image with 8 bits per channel.
#[derive(Clone)]
struct Image {
    width: usize,
    height: usize,
    data: Vec<u8>,
}

impl Image {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            data: vec![0; width * height * 4],
        }
    }

    fn decode(input: &[u8]) -> Result<Self, String> {
        let mut decoder = png::Decoder::new(Cursor::new(input));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().map_err(|e| e.to_string())?;

        let size = reader
            .output_buffer_size()
            .ok_or("The image is too large")?;
        let mut buffer = vec![0; size];
        let info = reader.next_frame(&mut buffer).map_err(|e| e.to_string())?;
        let pixels = &buffer[..info.buffer_size()];

        let data = match info.color_type {
            png::ColorType::Rgba => pixels.to_vec(),
            png::ColorType::Rgb => pixels
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect(),
            png::ColorType::GrayscaleAlpha => pixels
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[0], p[0], p[1]])
                .collect(),
            png::ColorType::Grayscale => pixels.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            // `normalize_to_color8` expands palettes to RGB(A).
            png::ColorType::Indexed => return Err("Unexpected indexed image".into()),
        };

        Ok(Self {
            width: info.width as usize,
            height: info.height as usize,
            data,
        })
    }

    fn encode_png(&self) -> Result<Vec<u8>, String> {
        let mut output = Vec::new();
        let mut encoder = png::Encoder::new(&mut output, self.width as u32, self.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::High);

        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer
            .write_image_data(&self.data)
            .map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;

        Ok(output)
    }

    /// Centers a non-square image on a transparent square.
    fn into_square(self) -> Self {
        if self.width == self.height {
            return self;
        }

        let edge = self.width.max(self.height);
        // Halves are rounded up.
        let left = (edge - self.width).div_ceil(2);
        let top = (edge - self.height).div_ceil(2);

        let mut square = Self::new(edge, edge);
        for (y, row) in self.data.chunks_exact(self.width * 4).enumerate() {
            let start = ((top + y) * edge + left) * 4;
            square.data[start..start + row.len()].copy_from_slice(row);
        }
        square
    }

    fn channel(&self, index: usize) -> Vec<u8> {
        self.data.iter().skip(index).step_by(4).copied().collect()
    }

    /// Scales a square image to `size` x `size` pixels.
    fn scale(&self, size: usize, quality: Quality) -> Self {
        match quality {
            Quality::NearestNeighbor => self.nearest_neighbor(size),
            Quality::Bicubic => self.interpolate(size, bicubic),
            Quality::Bezier => self.interpolate(size, bezier),
        }
    }

    fn nearest_neighbor(&self, size: usize) -> Self {
        let mut output = Self::new(size, size);
        for (i, pixel) in output.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = (i % size) * self.width / size;
            let y = (i / size) * self.height / size;
            let source = (y * self.width + x) * 4;
            pixel.copy_from_slice(&self.data[source..source + 4]);
        }
        output
    }

    /// Interpolates to the multiple of `size` closest to the source, then
    /// averages blocks of pixels down to `size`.
    fn interpolate(&self, size: usize, f: Interpolation) -> Self {
        let factor = (self.width / size).max(1);
        let scaled = size * factor;

        // Resize horizontally.
        let mut wide = Self::new(scaled, self.height);
        for x in 0..scaled {
            let (indexes, t) = neighbors(x, self.width, scaled);
            for y in 0..self.height {
                let source = y * self.width;
                for k in 0..4 {
                    let p = indexes.map(|i| i.map(|i| self.data[(source + i) * 4 + k] as f64));
                    wide.data[(y * scaled + x) * 4 + k] = f(extrapolate(p), t);
                }
            }
        }

        // Resize vertically.
        let mut full = Self::new(scaled, scaled);
        for (y, row) in full.data.chunks_exact_mut(scaled * 4).enumerate() {
            let (indexes, t) = neighbors(y, self.height, scaled);
            for (i, value) in row.iter_mut().enumerate() {
                let p = indexes.map(|n| n.map(|n| wide.data[n * scaled * 4 + i] as f64));
                *value = f(extrapolate(p), t);
            }
        }

        if factor == 1 {
            return full;
        }

        let mut output = Self::new(size, size);
        for (i, pixel) in output.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (left, top) = (i % size * factor, i / size * factor);
            let mut sum = [0u32; 4];
            let mut visible = 0;

            for y in top..top + factor {
                let start = (y * scaled + left) * 4;
                for p in full.data[start..start + factor * 4].as_chunks::<4>().0 {
                    // Fully transparent pixels must not affect the color.
                    if p[3] > 0 {
                        for k in 0..3 {
                            sum[k] += p[k] as u32;
                        }
                        visible += 1;
                    }
                    sum[3] += p[3] as u32;
                }
            }

            if visible > 0 {
                for k in 0..3 {
                    pixel[k] = round_div(sum[k], visible);
                }
            }
            pixel[3] = round_div(sum[3], (factor * factor) as u32);
        }
        output
    }
}

/// Interpolates between the second and the third of four values.
type Interpolation = fn([f64; 4], f64) -> u8;

/// The four source positions around a target position, `None` being outside of
/// the image, and the distance from the second one.
fn neighbors(target: usize, source_len: usize, target_len: usize) -> ([Option<usize>; 4], f64) {
    let position = (target * (source_len - 1)) as f64 / target_len as f64;
    let i = position as usize;
    let inside = |i: usize| (i < source_len).then_some(i);

    (
        [i.checked_sub(1), Some(i), inside(i + 1), inside(i + 2)],
        position - i as f64,
    )
}

/// Replaces the values outside of the image.
fn extrapolate([p0, p1, p2, p3]: [Option<f64>; 4]) -> [f64; 4] {
    let p1 = p1.unwrap_or_default();
    let p2 = p2.unwrap_or(p1);
    [
        p0.unwrap_or(2.0 * p1 - p2),
        p1,
        p2,
        p3.unwrap_or(2.0 * p2 - p1),
    ]
}

fn bicubic([p0, p1, p2, p3]: [f64; 4], t: f64) -> u8 {
    let a = p3 - p2 - p0 + p1;
    // The cast truncates the value and limits it to 0..=255.
    (a * (t * t * t) + (p0 - p1 - a) * (t * t) + (p2 - p0) * t + p1) as u8
}

fn bezier([p0, p1, p2, p3]: [f64; 4], t: f64) -> u8 {
    let s = 1.0 - t;
    let c1 = p1 + (p2 - p0) / 4.0;
    let c2 = p2 - (p3 - p1) / 4.0;
    let value =
        (p1 * s * s * s) + (3.0 * c1 * s * s * t) + (3.0 * c2 * s * t * t) + (p2 * t * t * t);
    (value + 0.5) as u8
}

/// Divides and rounds to the nearest integer. The result must fit in a byte.
fn round_div(sum: u32, count: u32) -> u8 {
    ((sum + count / 2) / count) as u8
}

/// Provides the source image in several sizes, scaling it only once per size.
struct Scaler {
    source: Image,
    quality: Quality,
    images: HashMap<usize, Image>,
    pngs: HashMap<usize, Vec<u8>>,
}

impl Scaler {
    fn new(input: &[u8], quality: Quality) -> Result<Self, String> {
        Ok(Self {
            source: Image::decode(input)?.into_square(),
            quality,
            images: HashMap::new(),
            pngs: HashMap::new(),
        })
    }

    fn image(&mut self, size: usize) -> &Image {
        if self.source.width == size {
            return &self.source;
        }
        self.images
            .entry(size)
            .or_insert_with(|| self.source.scale(size, self.quality))
    }

    fn png(&mut self, size: usize) -> Result<&[u8], String> {
        if !self.pngs.contains_key(&size) {
            let png = self.image(size).encode_png()?;
            self.pngs.insert(size, png);
        }
        Ok(&self.pngs[&size])
    }
}

/// Creates an ICO file. If `bmp` is set, the sizes smaller than 64 pixels are
/// stored as bitmaps for older Windows versions, otherwise all are PNGs.
pub fn create_ico(input: &[u8], quality: Quality, bmp: bool) -> Result<Vec<u8>, String> {
    const SIZES: [usize; 9] = [256, 128, 96, 72, 64, 48, 32, 24, 16];

    let mut scaler = Scaler::new(input, quality)?;
    let mut images = Vec::new();
    let mut offset = 6 + SIZES.len() * 16;

    // ICONDIR: reserved, type (1 = icon), number of images
    let mut output = Vec::new();
    for value in [0, 1, SIZES.len() as u16] {
        output.extend(value.to_le_bytes());
    }

    for size in SIZES {
        let image: Cow<[u8]> = if bmp && size < 64 {
            dib(scaler.image(size)).into()
        } else {
            scaler.png(size)?.into()
        };

        // ICONDIRENTRY: width, height (0 = 256), colors, reserved
        let edge = if size >= 256 { 0 } else { size as u8 };
        output.extend([edge, edge, 0, 0]);
        output.extend(1u16.to_le_bytes()); // planes
        output.extend(32u16.to_le_bytes()); // bits per pixel
        output.extend((image.len() as u32).to_le_bytes());
        output.extend((offset as u32).to_le_bytes());

        offset += image.len();
        images.extend_from_slice(&image);
    }

    output.extend(images);
    Ok(output)
}

/// A bitmap without a file header, followed by the transparency mask.
fn dib(image: &Image) -> Vec<u8> {
    let mask_stride = image.width.div_ceil(32) * 4;
    let size = image.data.len() + mask_stride * image.height;
    let mut output = Vec::with_capacity(40 + size);

    // BITMAPINFOHEADER
    output.extend(40u32.to_le_bytes());
    output.extend((image.width as i32).to_le_bytes());
    output.extend((image.height as i32 * 2).to_le_bytes()); // including the mask
    output.extend(1u16.to_le_bytes()); // planes
    output.extend(32u16.to_le_bytes()); // bits per pixel
    output.extend(0u32.to_le_bytes()); // no compression
    output.extend((size as u32).to_le_bytes());
    output.extend(3780i32.to_le_bytes()); // 96 DPI
    output.extend(3780i32.to_le_bytes());
    output.extend([0; 8]); // palette

    // Bitmaps start with the bottom row.
    let rows = || image.data.chunks_exact(image.width * 4).rev();

    for row in rows() {
        output.extend(
            row.as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[2], p[1], p[0], p[3]]),
        );
    }
    for row in rows() {
        let mut mask = vec![0u8; mask_stride];
        for (x, pixel) in row.as_chunks::<4>().0.iter().enumerate() {
            if pixel[3] == 0 {
                mask[x / 8] |= 0x80 >> (x % 8);
            }
        }
        output.extend(mask);
    }

    output
}

/// Creates an ICNS file.
pub fn create_icns(input: &[u8], quality: Quality) -> Result<Vec<u8>, String> {
    // The order is the same as that of iconutil on macOS 10.14.
    const PNG_CHUNKS: [(&[u8; 4], usize); 8] = [
        (b"ic12", 64),
        (b"ic07", 128),
        (b"ic13", 256),
        (b"ic08", 256),
        (b"ic14", 512),
        (b"ic09", 512),
        (b"ic10", 1024),
        (b"ic11", 32),
    ];
    // These need a separate chunk with the uncompressed alpha channel.
    const RGB_CHUNKS: [(&[u8; 4], &[u8; 4], usize); 2] =
        [(b"il32", b"l8mk", 32), (b"is32", b"s8mk", 16)];

    let mut scaler = Scaler::new(input, quality)?;
    let mut output = b"icns\0\0\0\0".to_vec();

    let mut append = |os_type: &[u8; 4], data: &[u8]| {
        output.extend(os_type);
        output.extend((data.len() as u32 + 8).to_be_bytes());
        output.extend(data);
    };

    for (os_type, size) in PNG_CHUNKS {
        append(os_type, scaler.png(size)?);
    }
    for (os_type, mask_type, size) in RGB_CHUNKS {
        let image = scaler.image(size);
        let rgb: Vec<u8> = (0..3).flat_map(|k| pack_bits(&image.channel(k))).collect();
        append(os_type, &rgb);
        append(mask_type, &image.channel(3));
    }

    let length = output.len() as u32;
    output[4..8].copy_from_slice(&length.to_be_bytes());
    Ok(output)
}

/// Run-length encoding of ICNS: a byte below 128 is followed by 1 to 128
/// literal bytes, others repeat the next byte 3 to 130 times.
fn pack_bits(data: &[u8]) -> Vec<u8> {
    let run_length = |start: usize| {
        data[start..]
            .iter()
            .take(130)
            .take_while(|&&byte| byte == data[start])
            .count()
    };

    let mut output = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let run = run_length(i);
        if run >= 3 {
            output.extend([(run + 125) as u8, data[i]]);
            i += run;
        } else {
            let start = i;
            while i < data.len() && i - start < 128 && run_length(i) < 3 {
                i += 1;
            }
            output.push((i - start - 1) as u8);
            output.extend(&data[start..i]);
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUALITIES: [Quality; 3] = [Quality::NearestNeighbor, Quality::Bicubic, Quality::Bezier];

    fn png(width: usize, height: usize) -> Vec<u8> {
        let mut image = Image::new(width, height);
        for (i, byte) in image.data.iter_mut().enumerate() {
            *byte = (i * 7 % 256) as u8;
        }
        image.encode_png().unwrap()
    }

    fn unpack_bits(data: &[u8]) -> Vec<u8> {
        let mut output = Vec::new();
        let mut i = 0;
        while i < data.len() {
            let n = data[i] as usize;
            if n >= 128 {
                output.extend(vec![data[i + 1]; n - 125]);
                i += 2;
            } else {
                output.extend(&data[i + 1..i + n + 2]);
                i += n + 2;
            }
        }
        output
    }

    #[test]
    fn ico_entries_point_to_their_images() {
        for (bmp, pngs) in [(true, 5), (false, 9)] {
            let ico = create_ico(&png(40, 40), Quality::Bezier, bmp).unwrap();
            let u32_at = |i: usize| u32::from_le_bytes(ico[i..i + 4].try_into().unwrap()) as usize;

            assert_eq!(ico[..6], [0, 0, 1, 0, 9, 0]);
            let mut end = 6 + 9 * 16;
            for i in 0..9 {
                let (len, offset) = (u32_at(6 + i * 16 + 8), u32_at(6 + i * 16 + 12));
                assert_eq!(offset, end);
                assert_eq!(ico[offset..].starts_with(b"\x89PNG"), i < pngs);
                end += len;
            }
            assert_eq!(ico.len(), end);
        }
    }

    #[test]
    fn icns_has_all_chunks() {
        let icns = create_icns(&png(40, 40), Quality::Bicubic).unwrap();
        let mut types = Vec::new();
        let mut i = 8;
        while i < icns.len() {
            types.push(String::from_utf8(icns[i..i + 4].to_vec()).unwrap());
            i += u32::from_be_bytes(icns[i + 4..i + 8].try_into().unwrap()) as usize;
        }

        assert_eq!(i, icns.len());
        assert_eq!(icns[4..8], (icns.len() as u32).to_be_bytes());
        assert_eq!(
            types.join(" "),
            "ic12 ic07 ic13 ic08 ic14 ic09 ic10 ic11 il32 l8mk is32 s8mk"
        );
    }

    #[test]
    fn solid_color_is_kept() {
        let mut image = Image::new(100, 100);
        for pixel in image.data.chunks_exact_mut(4) {
            pixel.copy_from_slice(&[10, 200, 30, 255]);
        }
        for quality in QUALITIES {
            for size in [16, 100, 256] {
                let scaled = image.scale(size, quality);
                assert_eq!(scaled.data.len(), size * size * 4);
                assert!(scaled
                    .data
                    .chunks_exact(4)
                    .all(|pixel| pixel == [10, 200, 30, 255]));
            }
        }
    }

    #[test]
    fn non_square_images_are_centered() {
        let image = Image {
            width: 1,
            height: 3,
            data: vec![255; 12],
        };
        let alpha = image.into_square().channel(3);
        assert_eq!(alpha, [0, 255, 0, 0, 255, 0, 0, 255, 0]);
    }

    #[test]
    fn tiny_images_work() {
        for quality in QUALITIES {
            create_ico(&png(1, 1), quality, true).unwrap();
            create_icns(&png(2, 1), quality).unwrap();
        }
    }

    #[test]
    fn invalid_input_is_an_error() {
        assert!(create_ico(b"not a png", Quality::Bezier, true).is_err());
        let truncated = &png(64, 64)[..100];
        assert!(create_icns(truncated, Quality::Bezier).is_err());
    }

    #[test]
    fn pack_bits_round_trips() {
        let mut data = vec![1, 2, 2, 3, 3, 3];
        data.extend([9; 300]);
        data.extend((0..=255).chain(0..=255));
        data.extend([4, 4]);
        assert_eq!(unpack_bits(&pack_bits(&data)), data);
        assert!(pack_bits(&[]).is_empty());
    }
}
