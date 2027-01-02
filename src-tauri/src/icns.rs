//! Writes ICNS files.

use rayon::prelude::*;

use crate::raster::Image;
use crate::resample::{fit, Quality};

type OsType = &'static [u8; 4];

enum Format {
    /// Compressed colors in the first chunk, the plain alpha channel in the second
    Rgb(OsType, OsType),
    /// The same PNG file in all chunks, such as 256x256 and 128x128@2x
    Png(&'static [OsType]),
}

const ICONS: [(usize, &[Format]); 7] = [
    (16, &[Format::Rgb(b"is32", b"s8mk")]),
    (
        32,
        &[Format::Rgb(b"il32", b"l8mk"), Format::Png(&[b"ic11"])],
    ),
    (64, &[Format::Png(&[b"ic12"])]),
    (128, &[Format::Png(&[b"ic07"])]),
    (256, &[Format::Png(&[b"ic13", b"ic08"])]),
    (512, &[Format::Png(&[b"ic14", b"ic09"])]),
    (1024, &[Format::Png(&[b"ic10"])]),
];

/// Creates an ICNS file.
pub fn create(image: &Image, quality: Quality) -> Result<Vec<u8>, String> {
    let chunks = ICONS
        .par_iter()
        .map(|&(size, formats)| {
            let icon = fit(image, size, quality);
            let mut chunks = Vec::new();
            for format in formats {
                match format {
                    Format::Rgb(colors, mask) => {
                        let rgb = [0, 1, 2].map(|i| compress(&channel(&icon, i)));
                        push_chunk(&mut chunks, colors, &rgb.concat());
                        push_chunk(&mut chunks, mask, &channel(&icon, 3));
                    }
                    Format::Png(types) => {
                        let png = icon.encode_png()?;
                        for os_type in *types {
                            push_chunk(&mut chunks, os_type, &png);
                        }
                    }
                }
            }
            Ok(chunks)
        })
        .collect::<Result<Vec<_>, String>>()?;

    // The file itself has the structure of a chunk.
    let mut file = Vec::new();
    push_chunk(&mut file, b"icns", &chunks.concat());
    Ok(file)
}

fn push_chunk(output: &mut Vec<u8>, os_type: OsType, data: &[u8]) {
    let len = os_type.len() + size_of::<u32>() + data.len();
    output.extend(os_type);
    output.extend((len as u32).to_be_bytes());
    output.extend(data);
}

fn channel(icon: &Image, index: usize) -> Vec<u8> {
    icon.pixels().iter().map(|pixel| pixel[index]).collect()
}

/// Compresses a channel. There are two kinds of blocks:
///
/// - 0 to 127: 1 to 128 bytes follow.
/// - 128 to 255: The next byte is repeated 3 to 130 times.
fn compress(channel: &[u8]) -> Vec<u8> {
    let mut output = Vec::new();
    let mut literals = Vec::new();

    let flush = |output: &mut Vec<u8>, literals: &mut Vec<u8>| {
        for block in literals.chunks(128) {
            output.push(block.len() as u8 - 1);
            output.extend(block);
        }
        literals.clear();
    };

    let runs = channel.chunk_by(|a, b| a == b);
    for run in runs.flat_map(|run| run.chunks(130)) {
        if run.len() < 3 {
            literals.extend(run);
        } else {
            flush(&mut output, &mut literals);
            output.extend([(run.len() - 3) as u8 + 128, run[0]]);
        }
    }
    flush(&mut output, &mut literals);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decompress(mut data: &[u8]) -> Vec<u8> {
        let mut output = Vec::new();
        while let [kind, rest @ ..] = data {
            let kind = *kind as usize;
            if kind < 128 {
                output.extend(&rest[..=kind]);
                data = &rest[kind + 1..];
            } else {
                output.extend(vec![rest[0]; kind - 125]);
                data = &rest[1..];
            }
        }
        output
    }

    #[test]
    fn all_icons_are_written() {
        let mut image = Image::new(40, 40);
        for (i, byte) in image.data.iter_mut().enumerate() {
            *byte = (i * 7 % 256) as u8;
        }
        let file = create(&image, Quality::Mitchell).unwrap();
        assert!(file.starts_with(b"icns"));
        assert_eq!(file[4..8], (file.len() as u32).to_be_bytes());

        let mut icons = Vec::new();
        let mut rest = &file[8..];
        while !rest.is_empty() {
            let len = u32::from_be_bytes(rest[4..8].try_into().unwrap()) as usize;
            let (chunk, next) = rest.split_at(len);
            let os_type = std::str::from_utf8(&chunk[..4]).unwrap();
            let data = &chunk[8..];
            let size = match os_type {
                "is32" | "il32" => (decompress(data).len() / 3).isqrt(),
                "s8mk" | "l8mk" => data.len().isqrt(),
                _ => Image::decode_png(data).unwrap().width,
            };
            icons.push((os_type, size));
            rest = next;
        }
        assert_eq!(
            icons,
            [
                ("is32", 16),
                ("s8mk", 16),
                ("il32", 32),
                ("l8mk", 32),
                ("ic11", 32),
                ("ic12", 64),
                ("ic07", 128),
                ("ic13", 256),
                ("ic08", 256),
                ("ic14", 512),
                ("ic09", 512),
                ("ic10", 1024),
            ]
        );
    }

    #[test]
    fn compression_round_trips() {
        let mut data = vec![1, 2, 2, 3, 3, 3];
        data.extend([9; 300]);
        data.extend((0..=255).chain(0..=255));
        data.extend([4, 4]);
        assert_eq!(decompress(&compress(&data)), data);

        assert_eq!(compress(&[7; 132]), [255, 7, 1, 7, 7]);
        assert_eq!(compress(&[1, 2, 3, 3, 3]), [1, 1, 2, 128, 3]);
        assert!(compress(&[]).is_empty());
    }
}
