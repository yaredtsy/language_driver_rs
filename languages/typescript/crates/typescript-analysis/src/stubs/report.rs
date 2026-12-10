//! What `stubs check` says about a loaded program: for each stub file, each row's state. Owned data only (rule 3): nothing here is a `Row`, a `Place` or an
//! engine type. `Sem::stub_report` (in `sem/stubs.rs`, the one place that has both the rows and the engine) fills it; `Project::stubs_report` returns it.

/// Every stub file that gave a row, and the rows that name one declaration twice. See `Project::stubs_report`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct StubReport {
    /// The shipped files first, then the user's by name; a file that gave no row is not in the list (the caller knows the files it read).
    pub files: Vec<StubFile>,
    /// Sorted by (declaration file, declaration line, calls).
    pub clashes: Vec<StubClash>,
}

/// One stub file and its rows. The counts of each state are the printer's to compute.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct StubFile {
    /// The file as the caller named it (`stubs/<name>.toml` for a shipped one).
    pub origin: String,
    /// Compiled into the analyzer, not given by the caller.
    pub shipped: bool,
    /// In the order of the lines of the file.
    pub rows: Vec<StubRow>,
}

/// One row of a stub file.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct StubRow {
    /// The line of the row's header, counted from 1.
    pub line: u32,
    /// The row's name as written (`Service.of`, `memo()`).
    pub name: String,
    pub state: StubState,
    /// What this version of the analyzer does not read in the row: one entry per sentence, as printed; `None` is a row that has no sentence.
    pub unread: Vec<Option<String>>,
}

/// What matching the row to this program's libraries found. (`sem::stubs::RowState` is the crate's own, not public; this is the one a caller sees.)
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StubState {
    /// The declarations the row names: file (relative to the root, or as the engine spells it outside the root) and 1-based line, sorted.
    Matched { declarations: Vec<(String, u32)> },
    /// The library the row is about is not in this program, and why.
    Idle { why: String },
    /// The row names something its library does not have, and what.
    Broken { why: String },
}

/// Two rows of one level that name one declaration with one count of `()`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct StubClash {
    /// The declaration: file and 1-based line.
    pub declaration: (String, u32),
    /// How many `()` follow the name in the rows.
    pub calls: u32,
    /// Both rows are shipped ones (ours to fix, not the user's); otherwise both are the user's.
    pub shipped: bool,
    /// The rows as (file, line): the first is the one used, the others are the ones that lose.
    pub rows: Vec<(String, u32)>,
}

/// A library function that has no row and that the project's calls give a function to, or use the value of: a row someone could write. See
/// `Project::stubs_missing`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct MissingStub {
    /// The module a row names (`zustand`, `@tanstack/react-query`; `typescript:lib` for a bundled declaration), or, when `through_reexport`, the path of the file
    /// that declares it.
    pub module: String,
    /// The row's name: the export path from the module, then one `()` for each call written after it (`create`, `Svc.of`, `create()`).
    pub name: String,
    /// The declaration the calls reach: file (relative to the root, or as the engine spells it) and 1-based line.
    pub declaration: (String, u32),
    /// The calls of it in the project's files.
    pub sites: u32,
    /// Calls with a function or class written in place as an argument, or the name of one of the project's.
    pub given_function: u32,
    /// Calls whose result is itself called, or has a member read.
    pub value_used: u32,
    /// No module of the program reaches the declaration by a name a row can write: `module` is a path, and a row cannot name it.
    pub through_reexport: bool,
}
