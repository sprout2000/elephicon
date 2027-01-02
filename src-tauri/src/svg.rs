//! Renders SVG files and rejects malicious ones.

use std::sync::{Arc, Mutex};

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::roxmltree::{Document, Node, ParsingOptions};
use resvg::usvg::{decompress_svgz, FontdbResolver, ImageHrefResolver, Options, Resolvers, Tree};

use crate::png2icons::Image;

/// The size of the largest icon in ICNS files.
const SIZE: f32 = 1024.0;

/// The deepest nesting of elements.
const MAX_DEPTH: u32 = 256;

/// Renders an SVG file so that its longer side has the size of the largest
/// icon.
///
/// It can take any amount of memory and time, so the app must not call it
/// outside of the sandbox.
pub fn render(input: &[u8]) -> Result<Image, String> {
    let decompressed;
    let input = if is_compressed(input) {
        decompressed = decompress_svgz(input).map_err(|e| e.to_string())?;
        &decompressed
    } else {
        input
    };
    let text = std::str::from_utf8(input).map_err(|e| e.to_string())?;
    let document = parse(text)?;
    check(&document)?;

    let options = Options {
        max_depth: MAX_DEPTH,
        ..Default::default()
    };
    // Loads the fonts when the first text needs them.
    let fonts = FontdbResolver::system();
    // SVG files can contain other SVG files.
    let nested_error = Mutex::new(None);
    let resolve_data = ImageHrefResolver::default_data_resolver();
    let resolvers = Resolvers {
        font: &fonts,
        image_href: ImageHrefResolver {
            resolve_data: Box::new(|mime, data: Arc<Vec<u8>>, options, resolvers| {
                if let Err(error) = check_nested(&data) {
                    *nested_error.lock().unwrap() = Some(error);
                    return None;
                }
                resolve_data(mime, data, options, resolvers)
            }),
            // Never reads other files.
            resolve_string: Box::new(|_, _, _| None),
        },
    };
    let tree = Tree::from_xmltree(&document, &options, &resolvers).map_err(|e| e.to_string())?;
    if let Some(error) = nested_error.lock().unwrap().take() {
        return Err(error);
    }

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

fn is_compressed(input: &[u8]) -> bool {
    input.starts_with(&[0x1f, 0x8b])
}

fn parse(text: &str) -> Result<Document<'_>, String> {
    let options = ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    Document::parse_with_options(text, options).map_err(|e| e.to_string())
}

/// Checks the data of an embedded image if it is an SVG file.
fn check_nested(data: &[u8]) -> Result<(), String> {
    let decompressed;
    let data = if is_compressed(data) {
        decompressed = decompress_svgz(data).map_err(|e| e.to_string())?;
        &decompressed
    } else {
        data
    };
    // Files that can't be parsed are not rendered.
    match std::str::from_utf8(data).map(parse) {
        Ok(Ok(document)) => check(&document),
        _ => Ok(()),
    }
}

/// Rejects files with scripts or links to other files. They would not be run or
/// loaded, but an icon doesn't need them.
fn check(document: &Document) -> Result<(), String> {
    document
        .descendants()
        .filter(Node::is_element)
        .try_for_each(check_element)
}

fn check_element(element: Node) -> Result<(), String> {
    let name = element.tag_name().name();
    let is_one_of = |names: &[&str]| names.iter().any(|n| n.eq_ignore_ascii_case(name));

    if is_one_of(&["script", "iframe", "object", "embed"]) {
        return Err(format!("The SVG file has a <{name}> element"));
    }
    for attribute in element.attributes() {
        let (key, value) = (attribute.name(), attribute.value());
        let is_event = attribute.namespace().is_none()
            && key
                .get(..2)
                .is_some_and(|start| start.eq_ignore_ascii_case("on"));
        if is_event {
            return Err(format!("The SVG file has an event handler: {key}"));
        }
        if has_scheme(value, "javascript:") {
            return Err(format!("The SVG file has a script in {key}"));
        }
        // Links of <a> elements are harmless.
        if key == "href"
            && is_one_of(&["image", "feImage", "use"])
            && !value.trim().is_empty()
            && !value.trim_start().starts_with('#')
            && !has_scheme(value, "data:")
        {
            return Err(format!("The SVG file links to another file: {value}"));
        }
    }
    Ok(())
}

/// Whether a URL has a scheme. Browsers ignore white space and control
/// characters in it.
fn has_scheme(url: &str, scheme: &str) -> bool {
    url.chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .map(|c| c.to_ascii_lowercase())
        .take(scheme.len())
        .eq(scheme.chars())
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
        let image = render(svg).unwrap();

        assert_eq!((image.width, image.height), (1024, 512));
        assert_eq!(pixel(&image, 100, 100), [255, 0, 0, 128]);
        assert_eq!(pixel(&image, 900, 100), [0, 0, 0, 0]);
    }

    #[test]
    fn text_is_rendered() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20">
            <text y="18" font-size="20">A</text>
        </svg>"##;
        let image = render(svg).unwrap();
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
        assert!(render(b"not an svg").is_err());
        assert!(render(b"<html></html>").is_err());
    }

    const PIXEL: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

    fn render_content(content: &str) -> Result<Image, String> {
        render(svg(content).as_bytes())
    }

    fn svg(content: &str) -> String {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 9 9">{content}</svg>"#
        )
    }

    fn nested(svg: &str) -> String {
        let data: String = svg.bytes().map(|byte| format!("%{byte:02x}")).collect();
        format!(r#"<image width="9" height="9" href="data:image/svg+xml,{data}"/>"#)
    }

    #[test]
    fn malicious_files_are_rejected() {
        for content in [
            "<script>alert(1)</script>",
            r#"<foreignObject><iframe xmlns="http://www.w3.org/1999/xhtml"/></foreignObject>"#,
            r#"<g onload="alert(1)"/>"#,
            r#"<g onClick="alert(1)"/>"#,
            r#"<a href="javascript:alert(1)"/>"#,
            r#"<a xlink:href=" Java&#10;Script:alert(1)"/>"#,
            r#"<image width="9" height="9" href="/etc/passwd"/>"#,
            r#"<image width="9" height="9" xlink:href="../a.png"/>"#,
            r#"<image width="9" height="9" href="file:///a.png"/>"#,
            r#"<image width="9" height="9" href="https://example.com/a.png"/>"#,
            r#"<image width="9" height="9" href="\\example.com\a.png"/>"#,
            r#"<use href="a.svg#b"/>"#,
            r#"<filter id="a"><feImage href="a.png"/></filter>"#,
        ] {
            let error = render_content(content).err().expect(content);
            assert!(error.starts_with("The SVG file"), "{content}: {error}");

            // In an SVG file in the SVG file
            let error = render_content(&nested(&svg(content))).err().expect(content);
            assert!(error.starts_with("The SVG file"), "{content}: {error}");
        }
    }

    #[test]
    fn harmless_files_are_accepted() {
        for content in [
            r#"<a href="https://example.com/"><rect width="9" height="9"/></a>"#,
            r##"<g id="a"/><use xlink:href="#a"/>"##,
            r#"<image href=""/>"#,
            r#"<foreignObject><div xmlns="http://www.w3.org/1999/xhtml"/></foreignObject>"#,
            "<text>javascript: onload=</text>",
        ] {
            assert!(render_content(content).is_ok(), "{content}");
        }
        // Illustrator declares entities.
        let svg = br#"<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd" [
            <!ENTITY ns_svg "http://www.w3.org/2000/svg">
        ]><svg xmlns="&ns_svg;" viewBox="0 0 9 9"/>"#;
        assert!(render(svg).is_ok());
    }

    #[test]
    fn embedded_images_are_rendered() {
        let rect = r##"<rect width="9" height="9" fill="#ff0000"/>"##;
        let image = render_content(&nested(&svg(rect))).unwrap();
        assert_eq!(pixel(&image, 512, 512), [255, 0, 0, 255]);

        let image =
            render_content(&format!(r#"<image width="9" height="9" href="{PIXEL}"/>"#)).unwrap();
        assert!(pixel(&image, 512, 512)[3] > 0);
    }

    #[test]
    fn external_entities_are_not_loaded() {
        let svg = br#"<!DOCTYPE svg [<!ENTITY a SYSTEM "file:///etc/passwd">]>
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><text>&a;</text></svg>"#;
        assert!(render(svg).is_err());
    }
}
