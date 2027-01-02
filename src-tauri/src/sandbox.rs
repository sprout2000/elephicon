//! Decodes image files in a process of its own.
//!
//! A tiny file can need more memory and time than any computer has. A process,
//! unlike a thread, can be stopped without harm to the app.

use std::alloc::{GlobalAlloc, Layout, System};
use std::io::{self, Read, Write};
use std::process::{self, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::input;
use crate::raster::Image;

/// The argument that makes the app decode the image file from stdin.
const ARGUMENT: &str = "--decode-image";

const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_MEMORY: usize = 1 << 30;
/// Enough for the deepest SVG files that the parser accepts.
const STACK_SIZE: usize = 64 << 20;

const OK: u8 = 0;
const ERROR: u8 = 1;

/// Counts the allocated bytes and exits when they exceed the limit, which only
/// the process for image files has. Failed allocations would abort the process,
/// and the system would report a crash.
pub struct Allocator {
    used: AtomicUsize,
    limit: AtomicUsize,
}

impl Allocator {
    pub const fn new() -> Self {
        Self {
            used: AtomicUsize::new(0),
            limit: AtomicUsize::new(usize::MAX),
        }
    }

    fn add(&self, size: usize) {
        let used = self.used.fetch_add(size, Relaxed).saturating_add(size);
        if used > self.limit.load(Relaxed) {
            // The exit itself may allocate.
            self.limit.store(usize::MAX, Relaxed);
            process::exit(1);
        }
    }

    fn remove(&self, size: usize) {
        self.used.fetch_sub(size, Relaxed);
    }
}

// SAFETY: All calls are forwarded to the system allocator.
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        self.add(layout.size());
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        self.add(layout.size());
        System.alloc_zeroed(layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // Both blocks can exist while the data is copied.
        self.add(new_size);
        let new = System.realloc(ptr, layout, new_size);
        self.remove(if new.is_null() {
            new_size
        } else {
            layout.size()
        });
        new
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout);
        self.remove(layout.size());
    }
}

/// Decodes the image file from stdin and returns `true` if this process was
/// started for that.
pub fn run_child(allocator: &'static Allocator) -> bool {
    if std::env::args_os().nth(1).is_none_or(|arg| arg != ARGUMENT) {
        return false;
    }
    allocator.limit.store(MAX_MEMORY, Relaxed);

    let decode = || {
        let mut input = Vec::new();
        io::stdin().read_to_end(&mut input).ok()?;
        let mut stdout = io::stdout().lock();
        match input::decode(&input) {
            Ok(image) => {
                stdout.write_all(&[OK]).ok()?;
                for edge in [image.width, image.height] {
                    stdout.write_all(&(edge as u32).to_le_bytes()).ok()?;
                }
                stdout.write_all(&image.data).ok()?;
            }
            Err(error) => {
                stdout.write_all(&[ERROR]).ok()?;
                stdout.write_all(error.as_bytes()).ok()?;
            }
        }
        stdout.flush().ok()
    };
    let thread = thread::Builder::new().stack_size(STACK_SIZE).spawn(decode);
    // The app notices an incomplete output.
    let _ = thread.map(|thread| thread.join());
    true
}

/// Decodes an image file in another process.
#[cfg_attr(test, allow(dead_code))]
pub fn decode_in_sandbox(input: Vec<u8>) -> Result<Image, String> {
    let app = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = Command::new(app);
    command.arg(ARGUMENT);
    read_image(run(command, input, TIMEOUT)?)
}

/// Runs a command and returns its output. It's killed after the timeout.
fn run(mut command: Command, input: Vec<u8>, timeout: Duration) -> Result<Vec<u8>, String> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stdin = child.stdin.take().ok_or("No stdin")?;
    let mut stdout = child.stdout.take().ok_or("No stdout")?;

    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        // Fails if the process has already exited.
        let _ = stdin.write_all(&input);
        drop(stdin);
        let mut output = Vec::new();
        let result = stdout.read_to_end(&mut output).map(|_| output);
        let _ = sender.send(result);
    });

    let result = receiver.recv_timeout(timeout);
    // It has either finished or takes too long.
    let _ = child.kill();
    let _ = child.wait();
    result
        .map_err(|_| "The image takes too long to decode")?
        .map_err(|e| e.to_string())
}

/// Reads the output of the process.
fn read_image(mut output: Vec<u8>) -> Result<Image, String> {
    const INCOMPLETE: &str = "The image needs too much memory";
    const HEADER_LEN: usize = 9;

    if let Some((&ERROR, error)) = output.split_first() {
        return Err(String::from_utf8_lossy(error).into_owned());
    }
    let &[OK, w0, w1, w2, w3, h0, h1, h2, h3] =
        output.first_chunk::<HEADER_LEN>().ok_or(INCOMPLETE)?
    else {
        return Err(INCOMPLETE.into());
    };
    let width = u32::from_le_bytes([w0, w1, w2, w3]) as usize;
    let height = u32::from_le_bytes([h0, h1, h2, h3]) as usize;
    output.drain(..HEADER_LEN);

    let len = width.checked_mul(height).and_then(|n| n.checked_mul(4));
    if len != Some(output.len()) {
        return Err(INCOMPLETE.into());
    }
    Ok(Image {
        width,
        height,
        data: output,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_is_checked() {
        let image = read_image(vec![OK, 1, 0, 0, 0, 2, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
        assert_eq!((image.width, image.height), (1, 2));
        assert_eq!(image.data, [1, 2, 3, 4, 5, 6, 7, 8]);

        for output in [&[][..], &[OK], &[OK, 1, 0, 0, 0, 2, 0, 0, 0, 1, 2, 3, 4]] {
            assert!(read_image(output.to_vec()).is_err());
        }
        assert_eq!(read_image(b"\x01reason".to_vec()).err().unwrap(), "reason");
    }

    #[cfg(unix)]
    #[test]
    fn slow_processes_are_killed() {
        let start = std::time::Instant::now();
        let mut command = Command::new("sleep");
        command.arg("60");
        assert!(run(command, vec![0; 1 << 20], Duration::from_millis(100)).is_err());
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[cfg(unix)]
    #[test]
    fn output_is_returned() {
        let input = b"input".to_vec();
        let output = run(Command::new("cat"), input.clone(), TIMEOUT).unwrap();
        assert_eq!(output, input);
    }
}
