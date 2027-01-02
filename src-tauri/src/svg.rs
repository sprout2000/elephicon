//! Renders SVG files.

use std::path::Path;

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{FontdbResolver, Options, Resolvers, Tree};

use crate::png2icons::Image;

/// The size of the largest icon in ICNS files.
const SIZE: f32 = 1024.0;

/// Renders an SVG file so that its longer side has the size of the largest
/// icon. Relative links to images are resolved from `dir`.
pub fn render(input: &[u8], dir: Option<&Path>) -> Result<Image, String> {
    let options = Options {
        resources_dir: dir.map(Path::to_path_buf),
        ..Default::default()
    };
    // Loads the fonts when the first text needs them.
    let fonts = FontdbResolver::system();
    let resolvers = Resolvers {
        font: &fonts,
        ..Default::default()
    };
    let tree = Tree::from_data(input, &options, &resolvers).map_err(|e| e.to_string())?;

    let size = tree.size();
    let scale = SIZE / size.width().max(size.height());
    let edge = |length: f32| (length * scale).round().max(1.0) as u32;
    let (width, height) = (edge(size.width()), edge(size.height()));

    let mut pixmap = Pixmap::new(width, height).ok_or("Invalid image size")?;
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );

    Ok(Image {
        width: width as usize,
        height: height as usize,
        data: pixmap.take_demultiplied(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(image: &Image, x: usize, y: usize) -> &[u8] {
        &image.data[(y * image.width + x) * 4..][..4]
    }

    #[test]
    fn small_images_are_enlarged() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 10">
            <rect width="10" height="10" fill="#ff0000" fill-opacity="0.5"/>
        </svg>"##;
        let image = render(svg, None).unwrap();

        assert_eq!((image.width, image.height), (1024, 512));
        assert_eq!(pixel(&image, 100, 100), [255, 0, 0, 128]);
        assert_eq!(pixel(&image, 900, 100), [0, 0, 0, 0]);
    }

    #[test]
    fn text_is_rendered() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20">
            <text y="18" font-size="20">A</text>
        </svg>"##;
        let image = render(svg, None).unwrap();
        // Systems without fonts can't render text.
        let has_fonts = {
            let mut fonts = resvg::usvg::fontdb::Database::new();
            fonts.load_system_fonts();
            !fonts.is_empty()
        };
        assert_eq!(image.data.iter().any(|&byte| byte > 0), has_fonts);
    }

    #[test]
    fn invalid_input_is_an_error() {
        assert!(render(b"not an svg", None).is_err());
        assert!(render(b"<html></html>", None).is_err());
    }
}
