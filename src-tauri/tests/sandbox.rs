//! Tests that the process for SVG files survives malicious ones.

use std::io::Write;
use std::process::{Command, Stdio};

/// Returns whether the app exits by itself, as opposed to a crash, and its output.
fn render(svg: &str) -> (bool, Vec<u8>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_elephicon"))
        .arg("--render-svg")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(svg.as_bytes())
        .unwrap();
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
fn files_are_rendered() {
    for depth in [1, 200] {
        let (exited, output) = render(&nest(depth));
        assert!(exited);
        assert_eq!(output.len(), 1 + 8 + 1024 * 512 * 4);
        assert_eq!(output[..9], [0, 0, 4, 0, 0, 0, 2, 0, 0]);
    }
}

#[test]
fn deep_files_are_errors() {
    for depth in [1000, 100_000] {
        let (exited, output) = render(&nest(depth));
        assert!(exited);
        assert_eq!(output[0], 1);
    }
}

#[test]
fn memory_is_limited() {
    // The header of a PNG file with 30000x30000 pixels, which need 3.6 GB
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAdTAAAHUwCAYAAABmJ/i6AAAADElEQVR4nGNgoAwAAABAAAG3NHzvAAAAAElFTkSuQmCC";
    let (exited, output) = render(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><image width="1" height="1" href="data:image/png;base64,{PNG}"/></svg>"#
    ));
    assert!(exited);
    assert!(output.is_empty());
}
