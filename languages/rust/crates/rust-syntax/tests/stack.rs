//! RS6-2 (`docs/04-rust/04-default-resolver/07-rs6-after-the-tag.md` §4): a stack overflow is not a panic, it aborts the process. A `+` chain of 10,000
//! terms and a method chain of 10,000 calls make trees 10,000 levels deep. The outline of each runs **on a thread of the size the driver is told to
//! use** (`DRIVER_STACK`), and not on the test harness's own 2 MiB thread. The files are written when the test runs (`CARGO_TARGET_TMPDIR`), not kept.
//!
//! **One thread the driver's number does not reach.** The engine does not free a parse tree where it is let go: `Drop for Parse<T>` (the engine's syntax crate)
//! sends it to a thread named `ParseNodeDropper`, spawned with no stack size, and freeing a tree recurses over its depth. That thread has Rust's
//! default, 2 MiB, or `RUST_MIN_STACK` bytes. At `DEPTH` levels it needs 832 KiB (it aborts at 768), and with 2 MiB it aborted at three times `DEPTH`.
//! Each test waits for it (`DROPPER_WAIT`), so that an overflow there ends the test too.
//!
//! `RS_STACK_KB=<n>` runs the same tests on a thread of that many KiB, to measure the smallest size that passes (an overflow aborts the process, so one
//! size is one process): `cargo test --release -p rust-syntax --test stack -- <test name> --exact`, from a loop over sizes.

use std::path::Path;
use std::thread;
use std::time::Duration;

use rust_syntax::{Edition, MarkerStyle, outline};

/// What the driver is told to give every thread that calls an analyzer function: reserved address space, not memory used, until the stack grows. The
/// same number as `rust-analysis/tests/stack.rs`, which is where it is measured: the call graph needs far more than the outline does (512 KiB is enough
/// here, in a release build).
const DRIVER_STACK: usize = 64 * 1024 * 1024;

/// Levels of nesting.
const DEPTH: usize = 10_000;

/// Long enough for `ParseNodeDropper` to free what was sent to it: it sleeps 100 ms between two looks at its queue. A test process that ended first would
/// not see that thread overflow.
const DROPPER_WAIT: Duration = Duration::from_millis(500);

fn stack_size() -> usize {
    std::env::var("RS_STACK_KB")
        .ok()
        .and_then(|kb| kb.parse::<usize>().ok())
        .map_or(DRIVER_STACK, |kb| kb * 1024)
}

/// The outline of `text`, written to a file and read back, on a thread with the driver's stack: how many defs it has, and how many syntax errors. A panic
/// in it is the test's failure; an overflow ends the process.
fn outline_of(file: &str, text: &str) -> (usize, usize) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("deep-nesting");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(file), text).unwrap();
    let text = std::fs::read_to_string(dir.join(file)).unwrap();
    let counts = thread::Builder::new()
        .stack_size(stack_size())
        .spawn(move || {
            let outline = outline(&text, Edition::LATEST, MarkerStyle::docstring("ID"));
            (outline.defs.len(), outline.syntax_errors.len())
        })
        .unwrap()
        .join()
        .unwrap();
    thread::sleep(DROPPER_WAIT);
    counts
}

#[test]
fn the_outline_of_a_long_plus_chain() {
    let terms = vec!["    f()"; DEPTH].join(" +\n");
    let text = format!("fn f() -> u32 {{\n    1\n}}\n\npub fn sum() -> u32 {{\n{terms}\n}}\n");
    // `f` and `sum`, and the parser took the whole depth
    assert_eq!(outline_of("plus.rs", &text), (2, 0));
}

#[test]
fn the_outline_of_a_long_method_chain() {
    let calls = vec!["        .m()"; DEPTH].join("\n");
    let text = format!(
        "pub struct B;\n\nimpl B {{\n    fn m(self) -> B {{\n        self\n    }}\n}}\n\npub fn chain() -> B {{\n    B\n{calls}\n}}\n"
    );
    // the struct, its impl, the method, `chain`
    assert_eq!(outline_of("chain.rs", &text), (4, 0));
}
