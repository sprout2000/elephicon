//! Writes ICO files.

use rayon::prelude::*;

use crate::raster::Image;
use crate::resample::{fit, Quality};

const SIZES: [usize; 9] = [16, 24, 32, 48, 64, 72, 96, 128, 256];

const FILE_HEADER_LEN: usize = 6;
const ENTRY_LEN: usize = 16;
const BITMAP_HEADER_LEN: u32 = 40;

/// Creates an ICO file. If `bmp` is set, the sizes smaller than 64 pixels are
/// stored as bitmaps for older Windows versions, otherwise all are PNGs.
pub fn create(image: &Image, quality: Quality, bmp: bool) -> Result<Vec<u8>, String> {
    let icons = SIZES
        .into_par_iter()
        .map(|size| {
            let icon = fit(image, size, quality);
            if bmp && size < 64 {
                Ok(bitmap(&icon))
            } else {
                icon.encode_png()
            }
        })
        .collect::<Result<Vec<_>, _>>()?;

    let mut file = Vec::new();
    push_u16(&mut file, 0); // reserved
    push_u16(&mut file, 1); // an icon, not a cursor
    push_u16(&mut file, SIZES.len() as u16);

    let mut offset = FILE_HEADER_LEN + SIZES.len() * ENTRY_LEN;
    for (size, icon) in SIZES.iter().zip(&icons) {
        // The byte overflows at 256 pixels, which are stored as 0.
        file.extend([*size as u8; 2]);
        file.extend([0; 2]); // no palette, reserved
        push_u16(&mut file, 1); // color planes
        push_u16(&mut file, 32); // bits per pixel
        push_u32(&mut file, icon.len() as u32);
        push_u32(&mut file, offset as u32);
        offset += icon.len();
    }
    for icon in icons {
        file.extend(icon);
    }
    Ok(file)
}

/// Creates a bitmap with BGRA pixels, which is followed by a mask with one bit
/// per pixel. The mask is for programs that don't know alpha channels.
fn bitmap(icon: &Image) -> Vec<u8> {
    let mut output = Vec::new();
    push_u32(&mut output, BITMAP_HEADER_LEN);
    push_u32(&mut output, icon.width as u32);
    push_u32(&mut output, icon.height as u32 * 2); // the pixels and the mask
    push_u16(&mut output, 1); // color planes
    push_u16(&mut output, 32); // bits per pixel
    output.resize(BITMAP_HEADER_LEN as usize, 0); // the rest is optional

    // The rows are stored from the bottom to the top.
    let rows = icon.pixels().chunks_exact(icon.width).rev();
    for &[r, g, b, a] in rows.clone().flatten() {
        output.extend([b, g, r, a]);
    }
    for row in rows {
        // Each row of the mask is filled up to 32 bits.
        for pixels in row.chunks(32) {
            let transparent = pixels.iter().enumerate().filter(|(_, pixel)| pixel[3] == 0);
            let bits = transparent.fold(0u32, |bits, (x, _)| bits | 1 << (31 - x));
            output.extend(bits.to_be_bytes());
        }
    }
    output
}

fn push_u16(output: &mut Vec<u8>, value: u16) {
    output.extend(value.to_le_bytes());
}

fn push_u32(output: &mut Vec<u8>, value: u32) {
    output.extend(value.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u32_at(data: &[u8], i: usize) -> usize {
        u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize
    }

    #[test]
    fn entries_point_to_their_icons() {
        let mut image = Image::new(40, 30);
        image.data.fill(200);
        for bmp in [true, false] {
            let file = create(&image, Quality::Mitchell, bmp).unwrap();
            assert_eq!(file[..6], [0, 0, 1, 0, 9, 0]);

            let mut end = 6 + 9 * 16;
            for (i, size) in SIZES.into_iter().enumerate() {
                let entry = &file[6 + i * 16..][..16];
                assert_eq!(entry[..2], [(size % 256) as u8; 2]);
                assert_eq!(u32_at(entry, 12), end);

                let icon = &file[end..][..u32_at(entry, 8)];
                if bmp && size < 64 {
                    assert_eq!((u32_at(icon, 0), u32_at(icon, 4)), (40, size));
                    assert_eq!(u32_at(icon, 8), size * 2);
                } else {
                    let icon = Image::decode_png(icon).unwrap();
                    assert_eq!((icon.width, icon.height), (size, size));
                }
                end += icon.len();
            }
            assert_eq!(file.len(), end);
        }
    }

    #[test]
    fn bitmaps_are_upside_down() {
        let mut icon = Image::new(33, 2);
        icon.pixels_mut().fill([1, 2, 3, 255]);
        icon.pixels_mut()[1] = [0; 4]; // in the first row
        icon.pixels_mut()[33 + 32] = [0; 4]; // in the second row

        let output = bitmap(&icon);
        let (pixels, mask) = output[40..].split_at(33 * 2 * 4);
        assert_eq!(pixels[..4], [3, 2, 1, 255]);
        assert_eq!(pixels[32 * 4..][..4], [0; 4]);
        assert_eq!(pixels[(33 + 1) * 4..][..4], [0; 4]);
        assert_eq!(mask, [0, 0, 0, 0, 0x80, 0, 0, 0, 0x40, 0, 0, 0, 0, 0, 0, 0]);
    }
}
