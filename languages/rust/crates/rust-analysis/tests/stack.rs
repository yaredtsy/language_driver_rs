//! RS6-2 (`docs/04-rust/04-default-resolver/07-rs6-after-the-tag.md` §4): a stack overflow is not a panic, it aborts the process, so a driver that
//! overflows on one file is gone for every file. A `+` chain of 10,000 terms and a method chain of 10,000 calls make trees 10,000 levels deep. The
//! engine lowers a body and infers its types by recursing over them. The outline, a call graph, and a session (which primes first) of each run **on a
//! thread of the size the driver is told to use** (`DRIVER_STACK`), which opens the project and drops it too. The files are written when the test runs
//! (`CARGO_TARGET_TMPDIR`), not kept; each chain is a project of its own, so one case never parses the other's file.
//!
//! **One thread the driver's number does not reach.** When the engine lets go of a parse tree it does not free it where it is: `Drop for Parse<T>`
//! (the engine's syntax crate) sends it to a thread named `ParseNodeDropper`, spawned with no stack size, and freeing a tree recurses over its depth.
//! That thread has Rust's default, 2 MiB, or `RUST_MIN_STACK` bytes. At `DEPTH` levels it needs 832 KiB (it aborts at 768), and with 2 MiB it aborted
//! at three times `DEPTH`. Each test waits for it (`DROPPER_WAIT`), so that an overflow there ends the test too.
//!
//! `RS_STACK_KB=<n>` runs the same tests on a thread of that many KiB, to measure the smallest size that passes (an overflow aborts the process, so one
//! size is one process): `cargo test --release -p rust-analysis --test stack -- <test name> --exact`, from a loop over sizes.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

use rust_analysis::{
    Budget, Cancel, EdgeTo, Entry, Graph, LoadOptions, MarkerStyle, Options, Placement, Project,
    Session, call_graph,
};
use rust_syntax::{Edition, outline};

mod common;
use common::one_load;

/// What the driver is told to give every thread that calls an analyzer function. Measured in a release build at `DEPTH` levels, in steps of 512 KiB: a
/// method chain passes at 11 MiB and aborts at 10.5, a `+` chain passes at 14 MiB and aborts at 13.5, through a session or not; the outline passes at the
/// first step, 512 KiB. Four times the largest is 56 MiB, and the next power of two 64: reserved address space, not memory used, until the stack grows.
const DRIVER_STACK: usize = 64 * 1024 * 1024;

/// Levels of nesting.
const DEPTH: usize = 10_000;

/// Long enough for `ParseNodeDropper` to free what was sent to it: it sleeps 100 ms between two looks at its queue. A test process that ended first would
/// not see that thread overflow.
const DROPPER_WAIT: Duration = Duration::from_millis(500);

const STYLE: MarkerStyle<'static> = MarkerStyle {
    label: "ID",
    placement: Placement::Docstring,
};

fn stack_size() -> usize {
    std::env::var("RS_STACK_KB")
        .ok()
        .and_then(|kb| kb.parse::<usize>().ok())
        .map_or(DRIVER_STACK, |kb| kb * 1024)
}

/// Runs `work` on a thread with the driver's stack, and gives back what it returned. A panic in it is the test's failure; an overflow ends the process.
fn on_the_drivers_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let result = thread::Builder::new()
        .stack_size(stack_size())
        .spawn(work)
        .unwrap()
        .join()
        .unwrap();
    thread::sleep(DROPPER_WAIT);
    result
}

/// A project of one crate, whose `src/lib.rs` is `text`.
fn project(name: &str, text: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(root.join("src")).unwrap();
    // `[workspace]`: it is a root of its own, not a member of the workspace whose `target/` it is in
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"deep\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[workspace]\n",
    )
    .unwrap();
    std::fs::write(root.join("src/lib.rs"), text).unwrap();
    root
}

/// `sum`: `f() + f() + …`, `DEPTH` terms.
fn plus() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let terms = vec!["    f()"; DEPTH].join(" +\n");
        project(
            "deep-plus",
            &format!("fn f() -> u32 {{\n    1\n}}\n\npub fn sum() -> u32 {{\n{terms}\n}}\n"),
        )
    })
}

/// `chain`: `B.m().m()…`, `DEPTH` calls.
fn chain() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let calls = vec!["        .m()"; DEPTH].join("\n");
        project(
            "deep-chain",
            &format!(
                "pub struct B;\n\nimpl B {{\n    fn m(self) -> B {{\n        self\n    }}\n}}\n\npub fn chain() -> B {{\n    B\n{calls}\n}}\n"
            ),
        )
    })
}

fn outline_of(root: &Path) -> usize {
    let text = std::fs::read_to_string(root.join("src/lib.rs")).unwrap();
    on_the_drivers_thread(move || outline(&text, Edition::LATEST, STYLE).defs.len())
}

fn entry(qualname: &str) -> Entry<'_> {
    Entry::Def {
        qualname,
        occurrence: 0,
    }
}

/// The edges of `graph`, and how many of them are calls into project code.
fn count(graph: &Graph) -> (usize, usize) {
    let resolved = graph
        .edges
        .iter()
        .filter(|edge| matches!(edge.to, EdgeTo::Context(..)))
        .count();
    (graph.edges.len(), resolved)
}

/// A project opened, asked and dropped, all on the driver's thread.
fn edges_of(root: &'static Path, qualname: &'static str) -> (usize, usize) {
    let _load = one_load();
    on_the_drivers_thread(move || {
        let project = Project::open(root, Path::new("src/lib.rs"), &LoadOptions::default())
            .expect("it loads");
        let graph = call_graph(
            &project,
            "src/lib.rs",
            &entry(qualname),
            &Options::new(STYLE),
            &Cancel::new(),
        )
        .expect("the entry is there");
        count(&graph)
    })
}

/// The same through a session, which primes the crate after it loads it: opened, asked and dropped on the driver's thread.
fn session_edges_of(root: &'static Path, qualname: &'static str) -> (usize, usize) {
    let _load = one_load();
    on_the_drivers_thread(move || {
        let session = Session::open(
            root,
            Path::new("src/lib.rs"),
            &LoadOptions::default(),
            Options::new(STYLE),
        )
        .expect("it loads");
        let graph = session
            .graph(
                "src/lib.rs",
                &entry(qualname),
                &Budget::default(),
                &Cancel::new(),
            )
            .expect("the entry is there");
        count(&graph)
    })
}

#[test]
fn the_outline_of_a_long_plus_chain() {
    // `f` and `sum`
    assert_eq!(outline_of(plus()), 2);
}

#[test]
fn the_outline_of_a_long_method_chain() {
    // the struct, its impl, the method, `chain`
    assert_eq!(outline_of(chain()), 4);
}

#[test]
fn the_call_graph_of_a_long_plus_chain() {
    // one call of `f` for each term
    assert_eq!(edges_of(plus(), "sum"), (DEPTH, DEPTH));
}

#[test]
fn the_call_graph_of_a_long_method_chain() {
    // one call of `m` for each link; `B` alone is a value, not a call
    assert_eq!(edges_of(chain(), "chain"), (DEPTH, DEPTH));
}

#[test]
fn a_session_over_a_long_plus_chain() {
    assert_eq!(session_edges_of(plus(), "sum"), (DEPTH, DEPTH));
}

#[test]
fn a_session_over_a_long_method_chain() {
    assert_eq!(session_edges_of(chain(), "chain"), (DEPTH, DEPTH));
}
