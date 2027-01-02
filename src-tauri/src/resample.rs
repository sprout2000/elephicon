//! Scales images with separable convolution filters.
//!
//! Each pixel of the result is the weighted average of the source pixels around
//! it. The filters are widened when an image is scaled down, so that all source
//! pixels count. The colors are multiplied by alpha, otherwise the invisible
//! color of transparent pixels would bleed into the edges.

use rayon::prelude::*;

use crate::raster::Image;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Quality {
    /// Copies the nearest pixel.
    Nearest,
    /// Linear interpolation, which is a bit blurry.
    Triangle,
    /// The cubic filter by Mitchell and Netravali. Sharper filters, such as
    /// Lanczos, tint the pixels next to edges with the complementary color.
    Mitchell,
}

/// A filter and the distance from which on it is 0.
#[derive(Clone, Copy)]
struct Filter {
    radius: f32,
    weight: fn(f32) -> f32,
}

const TRIANGLE: Filter = Filter {
    radius: 1.0,
    weight: |x| (1.0 - x.abs()).max(0.0),
};

const MITCHELL: Filter = Filter {
    radius: 2.0,
    weight: |x| {
        let x = x.abs();
        if x < 1.0 {
            ((21.0 * x - 36.0) * x * x + 16.0) / 18.0
        } else if x < 2.0 {
            (((-7.0 * x + 36.0) * x - 60.0) * x + 32.0) / 18.0
        } else {
            0.0
        }
    },
};

/// The source pixels that a target pixel is made of.
struct Window {
    start: usize,
    /// The sum is 1.
    weights: Vec<f32>,
}

/// Scales an image to fit into a transparent square and centers it there.
pub fn fit(image: &Image, size: usize, quality: Quality) -> Image {
    let longest = image.width.max(image.height);
    let scaled = |edge: usize| ((edge * size + longest / 2) / longest).max(1);
    let image = resize(image, scaled(image.width), scaled(image.height), quality);
    if image.width == image.height {
        return image;
    }

    let mut square = Image::new(size, size);
    let (left, top) = ((size - image.width) / 2, (size - image.height) / 2);
    let rows = square.pixels_mut().chunks_exact_mut(size).skip(top);
    for (target, source) in rows.zip(image.pixels().chunks_exact(image.width)) {
        target[left..left + image.width].copy_from_slice(source);
    }
    square
}

fn resize(image: &Image, width: usize, height: usize, quality: Quality) -> Image {
    if (image.width, image.height) == (width, height) {
        return image.clone();
    }
    match quality {
        Quality::Nearest => resize_nearest(image, width, height),
        Quality::Triangle => convolve(image, width, height, TRIANGLE),
        Quality::Mitchell => convolve(image, width, height, MITCHELL),
    }
}

fn resize_nearest(image: &Image, width: usize, height: usize) -> Image {
    // The source pixel at the center of the target pixel
    let nearest = |i: usize, source: usize, target: usize| (2 * i + 1) * source / (2 * target);
    let columns: Vec<_> = (0..width).map(|x| nearest(x, image.width, width)).collect();

    let mut output = Image::new(width, height);
    for (y, row) in output.pixels_mut().chunks_exact_mut(width).enumerate() {
        let source = &image.pixels()[nearest(y, image.height, height) * image.width..];
        for (pixel, &x) in row.iter_mut().zip(&columns) {
            *pixel = source[x];
        }
    }
    output
}

fn convolve(image: &Image, width: usize, height: usize, filter: Filter) -> Image {
    let columns = windows(image.width, width, filter);
    let rows = windows(image.height, height, filter);

    let mut output = Image::new(width, height);
    output
        .pixels_mut()
        .par_chunks_exact_mut(width)
        .zip(&rows)
        .for_each_init(
            || vec![[0.0; 4]; image.width],
            |line, (target, row)| {
                // First shrink the source rows to a line, then the line.
                line.fill([0.0; 4]);
                let sources = image.pixels()[row.start * image.width..].chunks_exact(image.width);
                for (source, &weight) in sources.zip(&row.weights) {
                    for (sum, pixel) in line.iter_mut().zip(source) {
                        add(sum, premultiply(*pixel), weight);
                    }
                }

                for (pixel, column) in target.iter_mut().zip(&columns) {
                    let mut sum = [0.0; 4];
                    for (&value, &weight) in line[column.start..].iter().zip(&column.weights) {
                        add(&mut sum, value, weight);
                    }
                    *pixel = unpremultiply(sum);
                }
            },
        );
    output
}

/// Calculates the windows of all target pixels along one axis.
fn windows(source: usize, target: usize, filter: Filter) -> Vec<Window> {
    let scale = source as f32 / target as f32;
    let stretch = scale.max(1.0);
    let radius = filter.radius * stretch;

    (0..target)
        .map(|i| {
            // Pixels are squares, so their centers are at .5.
            let center = (i as f32 + 0.5) * scale;
            let start = (center - radius).max(0.0) as usize;
            let end = ((center + radius).ceil() as usize).min(source);

            let mut weights: Vec<_> = (start..end)
                .map(|j| (filter.weight)((j as f32 + 0.5 - center) / stretch))
                .collect();
            // Also makes up for the pixels outside of the image.
            let sum: f32 = weights.iter().sum();
            weights.iter_mut().for_each(|weight| *weight /= sum);
            Window { start, weights }
        })
        .collect()
}

fn add(sum: &mut [f32; 4], value: [f32; 4], weight: f32) {
    for (sum, value) in sum.iter_mut().zip(value) {
        *sum += value * weight;
    }
}

fn premultiply([r, g, b, a]: [u8; 4]) -> [f32; 4] {
    let a = a as f32;
    [r as f32 * a, g as f32 * a, b as f32 * a, a]
}

fn unpremultiply([r, g, b, a]: [f32; 4]) -> [u8; 4] {
    // Casts limit the values to 0..=255, which the filters can exceed.
    let alpha = a.round() as u8;
    if alpha == 0 {
        return [0; 4];
    }
    let color = |value: f32| (value / a).round() as u8;
    [color(r), color(g), color(b), alpha]
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUALITIES: [Quality; 3] = [Quality::Nearest, Quality::Triangle, Quality::Mitchell];

    fn image(width: usize, height: usize, f: impl Fn(usize, usize) -> [u8; 4]) -> Image {
        let mut image = Image::new(width, height);
        for (i, pixel) in image.pixels_mut().iter_mut().enumerate() {
            *pixel = f(i % width, i / width);
        }
        image
    }

    #[test]
    fn solid_colors_are_kept() {
        for color in [[10, 200, 30, 255], [10, 200, 30, 100], [255; 4]] {
            let source = image(100, 100, |_, _| color);
            for quality in QUALITIES {
                for size in [1, 16, 99, 100, 256] {
                    let output = fit(&source, size, quality);
                    assert_eq!((output.width, output.height), (size, size));
                    assert!(output.pixels().iter().all(|&pixel| pixel == color));
                }
            }
        }
    }

    #[test]
    fn transparent_colors_do_not_bleed() {
        // Red next to transparent green
        let source = image(64, 64, |x, _| {
            if x < 30 {
                [255, 0, 0, 255]
            } else {
                [0, 255, 0, 0]
            }
        });
        for quality in QUALITIES {
            for size in [16, 100] {
                let output = fit(&source, size, quality);
                assert!(output
                    .pixels()
                    .iter()
                    .all(|&[r, g, b, a]| a == 0 || [r, g, b] == [255, 0, 0]));
            }
        }
    }

    #[test]
    fn all_source_pixels_count() {
        // Stripes of one pixel become gray.
        let source = image(256, 256, |x, _| {
            let value = (x % 2 * 255) as u8;
            [value, value, value, 255]
        });
        for quality in [Quality::Triangle, Quality::Mitchell] {
            let output = fit(&source, 32, quality);
            let rows = output.pixels().as_chunks::<32>().0;
            let inner = rows.iter().flat_map(|row| &row[4..28]);
            for &[value, ..] in inner {
                assert!((120..=135).contains(&value), "{quality:?}: {value}");
            }
        }
    }

    #[test]
    fn images_are_not_shifted() {
        let edge = 90;
        let source = image(edge, edge, |x, y| {
            let value = (x.min(edge - 1 - x) + y.min(edge - 1 - y)) as u8 * 2;
            [value, value, value, 255]
        });
        for quality in [Quality::Triangle, Quality::Mitchell] {
            for size in [16, 31, 200] {
                let output = fit(&source, size, quality);
                let at = |x: usize, y: usize| output.pixels()[y * size + x][0];
                for (x, y) in (0..size).flat_map(|y| (0..size).map(move |x| (x, y))) {
                    assert!(at(x, y).abs_diff(at(size - 1 - x, y)) <= 1);
                    assert!(at(x, y).abs_diff(at(x, size - 1 - y)) <= 1);
                }
            }
        }
    }

    #[test]
    fn non_square_images_are_centered() {
        for quality in QUALITIES {
            let output = fit(&image(20, 40, |_, _| [255; 4]), 16, quality);
            for row in output.pixels().as_chunks::<16>().0 {
                let visible: Vec<_> = (0..16).filter(|&x| row[x][3] > 0).collect();
                assert_eq!(visible, [4, 5, 6, 7, 8, 9, 10, 11]);
            }
            // Very narrow images don't disappear.
            let output = fit(&image(1000, 1, |_, _| [255; 4]), 16, quality);
            assert_eq!(output.pixels().iter().filter(|p| p[3] > 0).count(), 16);
        }
    }
}
