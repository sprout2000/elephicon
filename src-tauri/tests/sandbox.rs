//! Tests that the process for image files survives malicious ones.

use std::io::Write;
use std::process::{Command, Stdio};

/// Returns whether the app exits by itself, as opposed to a crash, and its output.
fn decode(file: &[u8]) -> (bool, Vec<u8>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_elephicon"))
        .arg("--decode-image")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(file).unwrap();
    let output = child.wait_with_output().unwrap();
    (output.status.code().is_some(), output.stdout)
}

fn nest(depth: usize) -> String {
    let (start, end) = (r#"<g opacity="0.9">"#, "</g>");
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2 1">{}<path d="M0 0h2v1h-2z"/>{}</svg>"#,
        start.repeat(depth),
        end.repeat(depth)
    )
}

#[test]
fn svg_files_are_rendered() {
    for depth in [1, 200] {
        let (exited, output) = decode(nest(depth).as_bytes());
        assert!(exited);
        assert_eq!(output.len(), 1 + 8 + 1024 * 512 * 4);
        assert_eq!(output[..9], [0, 0, 4, 0, 0, 0, 2, 0, 0]);
    }
}

#[test]
fn deep_svg_files_are_errors() {
    for depth in [1000, 100_000] {
        let (exited, output) = decode(nest(depth).as_bytes());
        assert!(exited);
        assert_eq!(output[0], 1);
    }
}

/// Creates a PNG file of `edge` x `edge` transparent pixels, but only with the
/// data of the first `rows`.
fn png(edge: u32, rows: usize) -> Vec<u8> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, edge, edge);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().unwrap();
    let mut stream = writer.stream_writer().unwrap();
    stream
        .write_all(&vec![0; rows * edge as usize * 4])
        .unwrap();
    let _ = stream.finish();
    drop(writer);
    file
}

#[test]
fn png_files_are_decoded() {
    let (exited, output) = decode(&png(500, 500));
    assert!(exited);
    assert_eq!(output.len(), 1 + 8 + 500 * 500 * 4);
    assert_eq!(output[..9], [0, 0xf4, 1, 0, 0, 0xf4, 1, 0, 0]);
}

#[test]
fn memory_is_limited() {
    // 3.6 GB of pixels
    let (exited, output) = decode(&png(30_000, 1));
    assert!(exited);
    assert!(output.is_empty());

    // The same in an SVG file
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAdTAAAHUwCAYAAABmJ/i6AAAADElEQVR4nGNgoAwAAABAAAG3NHzvAAAAAElFTkSuQmCC";
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><image width="1" height="1" href="data:image/png;base64,{PNG}"/></svg>"#
    );
    let (exited, output) = decode(svg.as_bytes());
    assert!(exited);
    assert!(output.is_empty());
}
