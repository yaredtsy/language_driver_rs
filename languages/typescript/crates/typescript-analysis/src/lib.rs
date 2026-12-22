//! SLOW: project loading, call sites, call graph. The `sem` module is the only code that imports the checker.

mod calls;
mod caps;
mod env;
mod eval;
mod flow;
mod key;
mod needs;
mod nested;
mod probe;
mod relevance;
#[cfg(test)]
mod scratch;
mod sem;
mod session;
mod stubs;
mod trust;
mod value;
mod walk;

use std::fmt;
use std::path::Path;

pub use analyzer_core::graph::{
    Basis, Context, ContextId, Cut, DefInfo, Edge, EdgeTo, Entry, External, Graph, Reason, Root,
    Site, StableDef, Stats, Status,
};
pub use analyzer_core::render::{Mark, Node, RenderOptions, render, to_text};
pub use analyzer_core::solve::{Budget, Cancel, Limits};
pub use analyzer_core::wire::{Frame, LineSpan, Sources, WireOptions, WireStyle, merge, wire};
pub use calls::{Breakdown, Options, Precision, breakdown, call_graph};
pub use key::CONTEXT_ID_VERSION;
pub use session::{Refreshed, Session};
pub use stubs::{
    MissingStub, StubClash, StubFile, StubProblem, StubProblemKind, StubReport, StubRow, StubState,
    Stubs,
};
pub use typescript_syntax::{DefKind, MarkerStyle, Placement, Span};

/// Config, package and lock files whose change means "load again". The last two are bun's text and binary lock files.
const ENVIRONMENT_GLOBS: [&str; 9] = [
    "**/tsconfig*.json",
    "**/jsconfig.json",
    "**/package.json",
    "**/package-lock.json",
    "**/npm-shrinkwrap.json",
    "**/yarn.lock",
    "**/pnpm-lock.yaml",
    "**/bun.lock",
    "**/bun.lockb",
];

/// The file names `ENVIRONMENT_GLOBS` spells in full (the ones with no `*`): `package.json`, `jsconfig.json` and the lock files. Beside each `node_modules` folder
/// a program looked into, a session stamps these, so an install that rewrites one is seen though nothing under `node_modules` is stamped.
fn exact_environment_names() -> impl Iterator<Item = &'static str> {
    ENVIRONMENT_GLOBS
        .iter()
        .filter_map(|glob| glob.strip_prefix("**/"))
        .filter(|name| !name.contains('*'))
}

/// Whether `ENVIRONMENT_GLOBS` already covers the file at `path`. Only the file name matters, for a path under the root: every glob starts with
/// `**/`. A path that is absolute is outside the root (`environment_inputs` entries are relative where they can be), and a glob relative to the
/// root cannot cover it.
fn matches_a_glob(path: &str) -> bool {
    if Path::new(path).is_absolute() {
        return false;
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    // the globs are `**/<name>` with at most one `*` in the name: what is left of the glob after `**/` is matched against the file name
    ENVIRONMENT_GLOBS.iter().any(|glob| {
        let pattern = glob.strip_prefix("**/").unwrap_or(glob);
        match pattern.split_once('*') {
            Some((head, tail)) => {
                name.len() >= head.len() + tail.len()
                    && name.starts_with(head)
                    && name.ends_with(tail)
            }
            None => name == pattern,
        }
    })
}

/// A loaded TypeScript / JavaScript program. Dropping it frees the program.
pub struct Project {
    /// The program, which also holds the library behaviour written as rows (`Sem::stubs`): the resolver asks them.
    sem: sem::Sem,
}

impl Project {
    /// Loads the project that owns `file` (relative to `root`, or absolute): the nearest `tsconfig.json` or `jsconfig.json` above it,
    /// searching no higher than `root`. With none, an inferred project: `file` alone is the root and its imports pull in the rest. A
    /// project that loads with type errors is not an error. A file that is not under `root` once `..` is resolved is [`OpenError::OutsideRoot`]:
    /// project code is under the root (D33), and the tree of a file beside it would name the machine's paths.
    ///
    /// The stubs are the shipped ones; [`Project::open_with`] gives others.
    pub fn open(root: &Path, file: &Path) -> Result<Project, OpenError> {
        Project::open_with(root, file, Stubs::shipped())
    }

    /// [`Project::open`] with the given `stubs`: the library behaviour (rows read from stub files, see [`Stubs`]) this program is analysed with. A caller
    /// that has none of its own uses `open`, which gives [`Stubs::shipped`]; [`Stubs::none`] is what every release before stubs did. The stubs belong
    /// to the program and live as long as it does.
    pub fn open_with(root: &Path, file: &Path, stubs: Stubs) -> Result<Project, OpenError> {
        Ok(Project {
            sem: sem::Sem::open(root, file)?.with_stubs(stubs),
        })
    }

    /// What each row of the stubs this program was opened with found in it: matched to declarations, idle (its library is not in the program) or broken
    /// (its library has no such name), with the rows that name one declaration twice. The table is built by the first call and kept for the life of the
    /// program, so asking again gives an equal report and costs no search. Files are in the order of `stubs check`: shipped first, then the user's by name.
    pub fn stubs_report(&self) -> StubReport {
        self.sem.stub_report()
    }

    /// The library functions that have no row (in these stubs) and that the project's calls give a function to, or use the value of: what to write a row
    /// for, most calls first. It reads every file of the project, so it is a command's question and never part of a request.
    pub fn stubs_missing(&self) -> Vec<MissingStub> {
        self.sem.stubs_missing()
    }

    /// The stubs this program was opened with.
    #[cfg_attr(not(test), expect(dead_code, reason = "read by S3"))]
    pub(crate) fn stubs(&self) -> &Stubs {
        self.sem.stubs()
    }

    /// `open`, and the paths a [`Session`] stamps to know the program is out of date (`Sem::open_tracked`), given when the build fails too.
    pub(crate) fn open_tracked(
        root: &Path,
        file: &Path,
        stubs: Stubs,
    ) -> (Result<Project, OpenError>, Vec<String>) {
        let (built, paths) = sem::Sem::open_tracked(root, file);
        (
            built.map(|sem| Project {
                sem: sem.with_stubs(stubs),
            }),
            paths,
        )
    }

    /// The project's own code, relative to the root with `/`, sorted: source code under the root (D33). Left out: `node_modules`, declaration files
    /// (`.d.ts`), the bundled libraries, and any file outside the root, which is `External` to the analysis.
    pub fn files(&self) -> Vec<String> {
        let mut files: Vec<String> = self
            .sem
            .files()
            .filter(|&file| self.sem.is_project_code(file))
            .filter_map(|file| self.sem.relative_path(file))
            .collect();
        files.sort();
        files
    }

    /// The config this program was built from, relative to the root (the one that holds the file, after following references and climbing),
    /// or `None` for an inferred project.
    pub fn config_file(&self) -> Option<&str> {
        self.sem.config_file()
    }

    /// What, if it changes, means "load this project again": globs for the config, package and lock files, then the exact config files that fed
    /// this program and no glob covers (an `extends` target such as `config/shared.json`, or a config skipped for a syntax error). An entry is
    /// relative to the root with `/`, or, for a config outside the root (`"extends": "../base.json"`), the engine's absolute path with `/`.
    /// The repo's own `.d.ts` files are not here: they are [`Project::declaration_files`].
    pub fn environment_inputs(&self) -> Vec<String> {
        let mut inputs: Vec<String> = ENVIRONMENT_GLOBS
            .iter()
            .map(|glob| (*glob).to_owned())
            .collect();
        inputs.extend(
            self.sem
                .config_files()
                .iter()
                .filter(|name| !matches_a_glob(name))
                .cloned(),
        );
        inputs
    }

    /// The repo's own declaration files (`.d.ts`) in the program, relative to the root, sorted. They are not in [`Project::files`], because nothing
    /// in them is analyzed, but a call into one resolves to the declaration and not to a def, so editing one must reload the project.
    pub fn declaration_files(&self) -> Vec<String> {
        let mut files: Vec<String> = self
            .sem
            .files()
            .filter(|&file| self.sem.is_repo_declaration_file(file))
            .filter_map(|file| self.sem.relative_path(file))
            .collect();
        files.sort();
        files
    }

    /// The defs of `file` (relative to the root) with this qualname, in source order: what a person must choose from when a qualname is not unique
    /// (D15: overloads without an implementation, a getter and its setter, merged declarations). `occurrence` is the number `Entry` takes. `None` when
    /// there is no such file, or it is not project code (D33): in `node_modules`, a declaration file, outside the root, or not TypeScript or JavaScript. Those
    /// have no entry (`call_graph`), so nothing is offered to choose from.
    pub fn defs_named(
        &self,
        file: &str,
        qualname: &str,
        marker: MarkerStyle<'_>,
    ) -> Option<Vec<DefMatch>> {
        self.sem.defs_named(file, qualname, marker)
    }
}

/// Not API: for this crate's tests (feature `__testing`).
#[cfg(feature = "__testing")]
#[doc(hidden)]
pub mod testing;

#[cfg(feature = "__proof")]
#[doc(hidden)]
pub mod proof {
    //! Not API. The real `Sem` and `File`, public only so a doctest (a separate crate) can name them in the proof that a `File<'p>` cannot
    //! outlive its `Sem`. `Sem::drop` frees the program with `unsafe`, and its `SAFETY` comment rests on this. A doctest on a wrapper would
    //! prove only the wrapper's own signature, so it uses the real types.
    //!
    //! ```compile_fail,E0505
    //! use std::path::Path;
    //! use typescript_analysis::proof::Sem;
    //!
    //! let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/three-files");
    //! let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
    //! let file = sem.file("src/main.ts").unwrap();
    //! drop(sem);
    //! let _still_used = file;
    //! ```
    //!
    //! The twin below differs only in the order of its last two lines, and must compile and run: a typo or a renamed function cannot hide
    //! behind the failure above, because it would break the twin too.
    //!
    //! ```
    //! use std::path::Path;
    //! use typescript_analysis::proof::Sem;
    //!
    //! let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/three-files");
    //! let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
    //! let file = sem.file("src/main.ts").unwrap();
    //! let _still_used = file;
    //! drop(sem);
    //! ```
    //!
    //! A handle must not cross threads: tsrs enters its regions per thread and one checker answers one question at a time, so nothing here
    //! claims a `File` is safe to move or share. (Whether that should change is TS5's question, when the driver asks for parallelism.)
    //!
    //! ```compile_fail,E0277
    //! use std::path::Path;
    //! use typescript_analysis::proof::Sem;
    //!
    //! let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/three-files");
    //! let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
    //! let file = sem.file("src/main.ts").unwrap();
    //! std::thread::scope(|scope| {
    //!     scope.spawn(move || drop(file));
    //! });
    //! ```
    //!
    //! ```
    //! use std::path::Path;
    //! use typescript_analysis::proof::Sem;
    //!
    //! let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/three-files");
    //! let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
    //! let file = sem.file("src/main.ts").unwrap();
    //! (move || drop(file))();
    //! ```
    //!
    //! Nor may two threads share one (`&File` crossing needs `File: Sync`):
    //!
    //! ```compile_fail,E0277
    //! use std::path::Path;
    //! use typescript_analysis::proof::Sem;
    //!
    //! let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/three-files");
    //! let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
    //! let file = sem.file("src/main.ts").unwrap();
    //! std::thread::scope(|scope| {
    //!     scope.spawn(|| {
    //!         let _shared = &file;
    //!     });
    //! });
    //! ```
    //!
    //! ```
    //! use std::path::Path;
    //! use typescript_analysis::proof::Sem;
    //!
    //! let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/three-files");
    //! let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
    //! let file = sem.file("src/main.ts").unwrap();
    //! (|| {
    //!     let _shared = &file;
    //! })();
    //! ```
    //!
    //! A `Func` (a def of one file's outline) is a handle too, so it has the same three proofs. It holds a `File` and an index, and gets
    //! its lifetime and its thread markers from the `File`:
    //!
    //! ```compile_fail,E0505
    //! use std::path::Path;
    //! use typescript_analysis::proof::Sem;
    //! use typescript_syntax::MarkerStyle;
    //!
    //! let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/entries");
    //! let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
    //! let func = sem.entry("src/main.ts", "dup", 0, MarkerStyle::docstring("ID")).unwrap();
    //! drop(sem);
    //! let _still_used = func;
    //! ```
    //!
    //! ```
    //! use std::path::Path;
    //! use typescript_analysis::proof::Sem;
    //! use typescript_syntax::MarkerStyle;
    //!
    //! let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/entries");
    //! let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
    //! let func = sem.entry("src/main.ts", "dup", 0, MarkerStyle::docstring("ID")).unwrap();
    //! let _still_used = func;
    //! drop(sem);
    //! ```
    //!
    //! ```compile_fail,E0277
    //! use std::path::Path;
    //! use typescript_analysis::proof::Sem;
    //! use typescript_syntax::MarkerStyle;
    //!
    //! let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/entries");
    //! let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
    //! let func = sem.entry("src/main.ts", "dup", 0, MarkerStyle::docstring("ID")).unwrap();
    //! std::thread::scope(|scope| {
    //!     scope.spawn(move || drop(func));
    //! });
    //! ```
    //!
    //! ```
    //! use std::path::Path;
    //! use typescript_analysis::proof::Sem;
    //! use typescript_syntax::MarkerStyle;
    //!
    //! let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/entries");
    //! let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
    //! let func = sem.entry("src/main.ts", "dup", 0, MarkerStyle::docstring("ID")).unwrap();
    //! (move || drop(func))();
    //! ```
    //!
    //! ```compile_fail,E0277
    //! use std::path::Path;
    //! use typescript_analysis::proof::Sem;
    //! use typescript_syntax::MarkerStyle;
    //!
    //! let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/entries");
    //! let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
    //! let func = sem.entry("src/main.ts", "dup", 0, MarkerStyle::docstring("ID")).unwrap();
    //! std::thread::scope(|scope| {
    //!     scope.spawn(|| {
    //!         let _shared = &func;
    //!     });
    //! });
    //! ```
    //!
    //! ```
    //! use std::path::Path;
    //! use typescript_analysis::proof::Sem;
    //! use typescript_syntax::MarkerStyle;
    //!
    //! let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/entries");
    //! let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
    //! let func = sem.entry("src/main.ts", "dup", 0, MarkerStyle::docstring("ID")).unwrap();
    //! (|| {
    //!     let _shared = &func;
    //! })();
    //! ```
    //!
    //! A `Sem` may move to another thread (a `Project` is opened on one and dropped on another: `tests/threads.rs`) but is not shared by
    //! reference: asking it questions runs the checker, and one checker answers one question at a time.
    //!
    //! ```compile_fail,E0277
    //! use std::path::Path;
    //! use typescript_analysis::proof::Sem;
    //!
    //! let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/three-files");
    //! let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
    //! std::thread::scope(|scope| {
    //!     scope.spawn(|| {
    //!         let _asked = sem.file("src/main.ts");
    //!     });
    //! });
    //! ```
    //!
    //! ```
    //! use std::path::Path;
    //! use typescript_analysis::proof::Sem;
    //!
    //! let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/three-files");
    //! let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
    //! (|| {
    //!     let _asked = sem.file("src/main.ts");
    //! })();
    //! ```
    //!
    //! A `Session` holds a `Project`, so it has the same two proofs: it may move to a worker thread (the driver opens it on one and serves on
    //! another), and two threads cannot hold `&Session` at once, because a request fills `Sem`'s `RefCell` caches.
    //!
    //! ```compile_fail,E0277
    //! use std::path::Path;
    //! use typescript_analysis::{MarkerStyle, Options, Session};
    //!
    //! let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/three-files");
    //! let session = Session::open(&root, Path::new("src/main.ts"), Options::new(MarkerStyle::docstring("ID"))).unwrap();
    //! std::thread::scope(|scope| {
    //!     scope.spawn(|| {
    //!         let _shared = &session;
    //!     });
    //! });
    //! ```
    //!
    //! ```
    //! use std::path::Path;
    //! use typescript_analysis::{MarkerStyle, Options, Session};
    //!
    //! let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/three-files");
    //! let session = Session::open(&root, Path::new("src/main.ts"), Options::new(MarkerStyle::docstring("ID"))).unwrap();
    //! std::thread::scope(|scope| {
    //!     scope.spawn(move || drop(session));
    //! });
    //! ```
    //!
    //! The error code is pinned for the reader: stable rustdoc ignores it (checked: pinning `E0499` still passes), and `RUSTC_BOOTSTRAP=1
    //! RUSTDOCFLAGS=-Zunstable-options cargo test --doc` enforces it (`E0505`, "cannot move out of `sem` because it is borrowed").
    pub use crate::sem::{File, Func, Sem};
}

/// The wire needs the text of a file to turn a call site (bytes relative to its function) into a line and a column. A project has it: the text of the
/// file in the loaded program, by its path relative to the root.
impl Sources for Project {
    fn text(&self, file: &str) -> Option<String> {
        self.sem.text_of(file)
    }
}

/// A def found by qualname: which of the same-named defs it is, what it is, where, and its marker.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct DefMatch {
    /// The number `Entry::occurrence` takes: 0-based, in source order.
    pub occurrence: u16,
    pub kind: DefKind,
    /// The whole def, in bytes of the file.
    pub range: Span,
    pub marker: Option<String>,
    /// Whether this def is the one the marker names: it carries one, and no def of the file that starts earlier carries the same text (D34 rule 1). Only the
    /// owner has the marker as its id; a def that carries a marker another def owns is identified by where it is, as a def with no marker is. `false` for
    /// a def with no marker. The outline reports the marker on both; this is how a driver says "`ID: SAME` is here, but `a` owns it" without a second look.
    pub owns_marker: bool,
}

/// Why a project did not load.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum OpenError {
    /// The root or the file does not exist, or the file is not a file.
    NoSuchFile,
    /// The config could not be read, or has a syntax error. The text is for a person.
    ConfigError(String),
    /// No config's program holds the file: its `include` / `exclude` leave it out, or it is not TypeScript or JavaScript at all.
    NotInProject {
        /// The nearest config, relative to the root, or `(inferred project)` when there was none.
        config: String,
        /// Configs the search had to skip because they did not parse, as `path: reason`. One of them may be the real owner of the file, so a
        /// person looking at "not in project" should look here first.
        skipped: Vec<String>,
    },
    /// The file is not under the root (D33): project code is under the root, so a file beside it or above it has no tree. `file` is relative to the root
    /// or absolute, and `..` in it is resolved before the check.
    OutsideRoot,
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenError::NoSuchFile => f.write_str("no such file"),
            OpenError::ConfigError(reason) => write!(f, "config error: {reason}"),
            OpenError::OutsideRoot => f.write_str("the file is outside the root"),
            OpenError::NotInProject { config, skipped } if skipped.is_empty() => {
                write!(f, "{config} does not include the file")
            }
            OpenError::NotInProject { config, skipped } => write!(
                f,
                "{config} does not include the file (configs skipped because they did not parse: {})",
                skipped.join("; ")
            ),
        }
    }
}

impl std::error::Error for OpenError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// `matches_a_glob` is read off `ENVIRONMENT_GLOBS`, so a glob added there covers its files here: a name written from each glob (`*` filled in) is
    /// covered, at the root and below it, and a path outside the root is not.
    #[test]
    fn every_environment_glob_covers_a_name_written_from_it() {
        // An absolute path is spelled with a drive on Windows; `/abs` alone is not absolute there.
        let abs = if cfg!(windows) { "C:/abs" } else { "/abs" };
        for glob in ENVIRONMENT_GLOBS {
            let name = glob.strip_prefix("**/").unwrap().replace('*', "-base");
            assert!(matches_a_glob(&name), "{glob}: {name}");
            assert!(matches_a_glob(&format!("a/b/{name}")), "{glob}: a/b/{name}");
            assert!(!matches_a_glob(&format!("{abs}/{name}")), "{glob}: {abs}");
            assert!(
                !matches_a_glob(&format!("{name}.bak")),
                "{glob}: {name}.bak"
            );
        }
        assert!(!matches_a_glob("src/main.ts"));
        assert!(!matches_a_glob("tsconfig"));
    }
}
