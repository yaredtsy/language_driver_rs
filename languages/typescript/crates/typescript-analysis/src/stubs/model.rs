//! The words of a stub sentence, as data. Nothing here reads text: `place.rs` does.

use std::collections::BTreeMap;
use std::fmt;

use analyzer_core::graph::digest;
use serde::Serialize;

use super::parse;
use super::shipped;

/// The sentences a step of this version reads, by their printed form ([`Sentence`]'s `Display`). Empty in S1: nothing reads a row yet. W2 adds
/// `arg0 -> return` and `return wraps arg0`; S3 and S4 add theirs. This is the one table: `stubs check` says which sentences are not in it, and the
/// guide of S1 step 5 takes its "fixed" and "may change" marks from it.
const READ_SENTENCES: &[&str] = &[];

/// Whether this version reads a row that has no sentence at all (a row written only to be named). False in S1.
const READS_ROW_WITHOUT_SENTENCE: bool = false;

/// Which kind of row a sentence belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum TargetKind {
    /// `[[function]]`: describes a call of the function.
    Function,
    /// `[[type]]`: describes any value of a library type; its only base is `this`.
    Type,
}

/// What a row is about: the part of a row that decides which sentences make sense.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Target {
    pub(crate) kind: TargetKind,
    pub(crate) package: Box<str>,
    /// The module, as an import writes it.
    pub(crate) module: Box<str>,
    /// `"Service.of"` is `["Service", "of"]`.
    pub(crate) name: Vec<Box<str>>,
    /// How many `()` end the name: 0 for `fn`, 1 for `fn()`.
    pub(crate) calls: u32,
}

/// A base that holds no other place.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Plain {
    Arg(u32),
    This,
    Return,
    /// `outer.argN`: an argument of the call before (a curried call).
    Outer(u32),
}

/// Where a place starts. `key(key(…))` has no value of this type, so no later code can meet one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Base {
    Plain(Plain),
    Key(Plain),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Step {
    Return,
    Param(u32),
    Result,
    Member(Box<str>),
}

/// Where a value is, seen from one call of the function.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Place {
    pub(crate) base: Base,
    pub(crate) steps: Vec<Step>,
}

/// `from -> to`: the value at `from` is also at `to`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Flow {
    pub(crate) from: Place,
    pub(crate) to: Place,
}

/// `outer wraps inner`: the function at `outer` calls the one at `inner` with the arguments it was given.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Wraps {
    pub(crate) outer: Place,
    pub(crate) inner: Place,
}

/// A sentence of one of the three fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Sentence {
    Flow(Flow),
    Wraps(Wraps),
    /// The function does not write a member of the object at this place.
    Keeps(Place),
}

/// Where a row came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Source {
    /// Compiled into the analyzer.
    Shipped,
    /// Given by the user.
    User,
}

/// Which file and line a row was read from.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Origin {
    // Field order is the sort order: Shipped rows before the user's, then by file and line.
    pub(crate) source: Source,
    pub(crate) file: Box<str>,
    /// The line of the row's `[[function]]` / `[[type]]` header, counted from 1.
    pub(crate) line: u32,
}

/// One row of a stub file: what is said about one function or type.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Row {
    pub(crate) target: Target,
    pub(crate) origin: Origin,
    pub(crate) flow: Vec<Flow>,
    pub(crate) wraps: Vec<Wraps>,
    pub(crate) keeps: Vec<Place>,
}

/// Every row the analysis may use: the shipped ones and the user's, in one fixed order, with a digest that says which rows they are.
///
/// Build it with [`Stubs::shipped`] or [`Stubs::none`], then add the user's files with [`Stubs::with`]. Nothing here opens a file: a
/// caller reads its files and hands over the text.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Stubs {
    rows: Vec<Row>,
    digest: [u8; 16],
}

impl Stubs {
    /// No row at all: what every release before stubs did.
    pub fn none() -> Stubs {
        Stubs::sorted(Vec::new())
    }

    /// The rows compiled into the analyzer.
    pub fn shipped() -> Stubs {
        let mut rows = Vec::new();
        for (origin, text) in shipped::FILES {
            let (read, problems) = parse::read(origin, text, Source::Shipped);
            // A problem in a shipped file is our bug. Debug builds (and so our tests) stop; a release build uses the rows that were read.
            debug_assert!(
                problems.is_empty(),
                "a shipped stub file has problems: {problems:?}"
            );
            rows.extend(read);
        }
        Stubs::sorted(rows)
    }

    /// These rows, and the ones read from the given `(origin, text)` files; `origin` is what a problem will say (a path, as the caller
    /// knows it). A file with a problem still gives its good rows. The problems of every file come back sorted by origin, line and
    /// column; the same files in another order give the same `Stubs` and the same problems.
    pub fn with(self, files: &[(&str, &str)]) -> (Stubs, Vec<StubProblem>) {
        let mut rows = self.rows;
        let mut problems = Vec::new();
        for (origin, text) in files {
            let (read, found) = parse::read(origin, text, Source::User);
            rows.extend(read);
            problems.extend(found);
        }
        problems.sort_by(|a, b| {
            (&a.origin, a.line, a.column, &a.what).cmp(&(&b.origin, b.line, b.column, &b.what))
        });
        (Stubs::sorted(rows), problems)
    }

    /// Says which rows these are, as 16 bytes: it differs when any row, or the file and line it was read from, differs. A session
    /// keeps it in its stamp, so a changed stub is a changed input.
    pub fn digest(&self) -> [u8; 16] {
        self.digest
    }

    /// For each file the rows came from (shipped files first, then the user's by name): how many rows it gave, and the sentences this version does not
    /// read (the table of `READ_SENTENCES`), in the order of the file: by the line of the row, then `flow`, `wraps`, `keeps` as the row has them (the
    /// rows themselves stay in their sorted order, which the digest and S2 use). A file that gave no row is not in the list. Nothing here is a `Row`: the CLI prints this and no more.
    pub fn report(&self) -> Vec<StubFile> {
        let mut files: BTreeMap<(Source, &str), StubFile> = BTreeMap::new();
        for row in &self.rows {
            let file = files
                .entry((row.origin.source, &row.origin.file))
                .or_insert_with(|| StubFile {
                    origin: row.origin.file.to_string(),
                    shipped: row.origin.source == Source::Shipped,
                    rows: 0,
                    unread: Vec::new(),
                });
            file.rows += 1;
            let mut name = row.target.name.join(".");
            for _ in 0..row.target.calls {
                name.push_str("()");
            }
            let sentences: Vec<String> = row
                .flow
                .iter()
                .map(|f| Sentence::Flow(f.clone()).to_string())
                .chain(
                    row.wraps
                        .iter()
                        .map(|w| Sentence::Wraps(w.clone()).to_string()),
                )
                .chain(
                    row.keeps
                        .iter()
                        .map(|k| Sentence::Keeps(k.clone()).to_string()),
                )
                .collect();
            if sentences.is_empty() && !READS_ROW_WITHOUT_SENTENCE {
                file.unread.push(UnreadSentence {
                    line: row.origin.line,
                    name,
                    sentence: None,
                });
                continue;
            }
            for sentence in sentences {
                if !READ_SENTENCES.contains(&sentence.as_str()) {
                    file.unread.push(UnreadSentence {
                        line: row.origin.line,
                        name: name.clone(),
                        sentence: Some(sentence),
                    });
                }
            }
        }
        let mut files: Vec<StubFile> = files.into_values().collect();
        for file in &mut files {
            // stable: the sentences of one row keep their order
            file.unread.sort_by_key(|u| u.line);
        }
        files
    }

    #[cfg_attr(not(test), expect(dead_code, reason = "read by S2"))]
    pub(crate) fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Every constructor ends here: the one place the order and the digest are made, so neither is ever stale.
    fn sorted(mut rows: Vec<Row>) -> Stubs {
        // 🦀 `Row` derives `Ord`: fields compare in the order they are written, so the order is target, origin (source, file, line),
        // then the sentences. A derived order is a total order on content, not on where a row happened to be read.
        rows.sort();
        // The digest goes through the model types: the derived `Serialize` of the sorted rows is the canonical form.
        let digest = digest(&rows);
        Stubs { rows, digest }
    }
}

/// One stub file as `stubs check` reports it. See [`Stubs::report`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct StubFile {
    /// The file as the caller named it (`stubs/<name>.toml` for a shipped one).
    pub origin: String,
    /// Compiled into the analyzer, not given by the caller.
    pub shipped: bool,
    /// How many rows the file gave.
    pub rows: u32,
    /// What this version of the analyzer does not read, in the order of the rows.
    pub unread: Vec<UnreadSentence>,
}

/// A sentence (or a row with none) that no step of this version reads: it is kept, and changes nothing yet.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnreadSentence {
    /// The line of the row's header, counted from 1.
    pub line: u32,
    /// The row's name as written (`Service.of`, `memo()`).
    pub name: String,
    /// The sentence as printed; `None` for a row that has no sentence.
    pub sentence: Option<String>,
}

/// What was wrong in a stub file, and where. `line` and `column` count from 1; a column counts characters.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct StubProblem {
    /// The file, as the caller named it (a path for a user's file, `stubs/<name>.toml` for a shipped one).
    pub origin: String,
    /// Counted from 1.
    pub line: u32,
    /// Counted from 1, in characters.
    pub column: u32,
    /// What is wrong.
    pub what: StubProblemKind,
}

/// What was wrong with one sentence, or with the file. The variants are named by what is wrong.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum StubProblemKind {
    /// The text is not TOML, or has a field this format does not know, or lacks one it requires. `toml`'s own message.
    FileNotReadable { message: Box<str> },
    /// `format` is not 1: a newer file is never half-read.
    UnsupportedFormat { found: i64 },
    /// A `name` that is not `segment ( "." segment )* ( "()" )*`.
    BadRowName,
    /// The text does not follow the grammar; reading stopped at this byte of the sentence.
    NotASentence { offset: usize },
    /// `this` in a `[[function]]` row whose name has no dot: there is no receiver.
    ThisWithoutReceiver,
    /// A `[[type]]` row has one place, `this` (and `key(this)`); anything else has no meaning there.
    TypeRowBaseNotThis,
    /// `outer.argN` in a row whose name does not end in `()`: there is no call before.
    OuterWithoutEarlierCall,
    /// A flow that ends at `argN`, `outer.argN` or `this` with no step: a call cannot change what its caller holds.
    FlowIntoCallerPlace,
    /// `key(…)` inside `key(…)`, a step inside `key(…)`, or a step after it: a key is a name written at the call and holds one value.
    KeyNotABareBase,
    /// `wraps` or `keeps` with a `key(…)`: not a sentence about a function or an object.
    KeyInWrapsOrKeeps,
}

impl fmt::Display for StubProblemKind {
    /// One sentence: what is wrong, and why it is not allowed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StubProblemKind::FileNotReadable { message } => {
                write!(f, "the file is not a stub file: {message}")
            }
            StubProblemKind::UnsupportedFormat { found } => write!(
                f,
                "`format = {found}` is not a format this version reads (it reads 1); a file of another format is never half-read"
            ),
            StubProblemKind::BadRowName => f.write_str(
                "the row's name is not one or more names joined by dots, then any number of `()`",
            ),
            StubProblemKind::NotASentence { offset } => write!(
                f,
                "the sentence does not follow the grammar; reading stopped at byte {offset} of the sentence"
            ),
            StubProblemKind::ThisWithoutReceiver => f.write_str(
                "`this` in a function whose name has no dot: there is no receiver, so no such place",
            ),
            StubProblemKind::TypeRowBaseNotThis => f.write_str(
                "a `[[type]]` row has one place, `this` (and `key(this)`): there is no other place for a value of a type",
            ),
            StubProblemKind::OuterWithoutEarlierCall => f.write_str(
                "`outer.argN` in a name that does not end in `()`: there is no call before this one",
            ),
            StubProblemKind::FlowIntoCallerPlace => f.write_str(
                "a flow into an argument, `outer.argN` or `this`: a call cannot change what its caller holds",
            ),
            StubProblemKind::KeyNotABareBase => f.write_str(
                "`key(…)` inside `key(…)`, or with a step inside or after it: a key is a name written at the call, and holds one value",
            ),
            StubProblemKind::KeyInWrapsOrKeeps => f.write_str(
                "`key(…)` in a `wraps` or `keeps` sentence: a key is not a function or an object",
            ),
        }
    }
}

impl fmt::Display for Plain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Plain::Arg(n) => write!(f, "arg{n}"),
            Plain::This => f.write_str("this"),
            Plain::Return => f.write_str("return"),
            Plain::Outer(n) => write!(f, "outer.arg{n}"),
        }
    }
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Step::Return => f.write_str("return"),
            Step::Param(n) => write!(f, "param{n}"),
            Step::Result => f.write_str("result"),
            Step::Member(name) => write!(f, "member({name})"),
        }
    }
}

impl fmt::Display for Place {
    /// The one spelling: no spaces, steps joined by dots.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.base {
            Base::Plain(p) => write!(f, "{p}")?,
            Base::Key(p) => write!(f, "key({p})")?,
        }
        for step in &self.steps {
            write!(f, ".{step}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Sentence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Sentence::Flow(Flow { from, to }) => write!(f, "{from} -> {to}"),
            Sentence::Wraps(Wraps { outer, inner }) => write!(f, "{outer} wraps {inner}"),
            Sentence::Keeps(place) => write!(f, "{place}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const MEMO: &str = "format = 1\npackage = \"p\"\n\n[[function]]\nmodule = \"p\"\nname = \"a\"\nflow = [\"arg0 -> return\"]\n";
    const WRAP: &str = "format = 1\npackage = \"p\"\n\n[[function]]\nmodule = \"p\"\nname = \"b\"\nwraps = [\"return wraps arg0\"]\n";
    const MIXED: &str = "format = 1\npackage = \"q\"\n\n[[function]]\nmodule = \"q\"\nname = \"good\"\nflow = [\"arg0 -> return\"]\n\n[[function]]\nmodule = \"q\"\nname = \"bad\"\nflow = [\"return -> arg0\"]\n";

    #[test]
    fn every_shipped_file_reads_without_a_problem() {
        for (origin, text) in shipped::FILES {
            let (rows, problems) = parse::read(origin, text, Source::Shipped);
            assert!(problems.is_empty(), "{origin}: {problems:?}");
            assert!(!rows.is_empty(), "{origin} has no row");
        }
    }

    #[test]
    fn shipped_twice_is_equal_with_the_same_digest() {
        let (a, b) = (Stubs::shipped(), Stubs::shipped());
        assert_eq!(a, b);
        assert_eq!(a.digest(), b.digest());
    }

    #[test]
    fn every_shipped_row_has_a_fixture() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stubs/shipped");
        for row in Stubs::shipped().rows() {
            let file = Path::new(&*row.origin.file);
            let stem = file.file_stem().unwrap().to_str().unwrap();
            let last = row.target.name.last().unwrap();
            let path = root.join(stem).join(format!("{last}.tsx"));
            let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
                panic!(
                    "row {last} of {}: no fixture {}: {e}",
                    row.origin.file,
                    path.display()
                )
            });
            assert!(
                text.contains(&format!("{last}(")),
                "{} does not call {last}",
                path.display()
            );
        }
    }

    #[test]
    fn none_has_no_row_and_its_digest_is_the_empty_list() {
        let none = Stubs::none();
        assert!(none.rows().is_empty());
        assert_eq!(none.digest(), digest(&Vec::<Row>::new()));
        assert_ne!(none.digest(), [0; 16]);
    }

    #[test]
    fn with_adds_the_users_rows_after_sorting() {
        let (stubs, problems) = Stubs::none().with(&[("w.toml", WRAP), ("m.toml", MEMO)]);
        assert!(problems.is_empty());
        let names: Vec<_> = stubs
            .rows()
            .iter()
            .map(|r| r.target.name[0].to_string())
            .collect();
        assert_eq!(names, ["a", "b"]);

        let shipped = Stubs::shipped();
        let n = shipped.rows().len();
        let (both, _) = shipped.with(&[("m.toml", MEMO)]);
        assert_eq!(both.rows().len(), n + 1);
        assert!(both.rows().windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(
            both.rows()
                .iter()
                .filter(|r| r.origin.source == Source::User)
                .count(),
            1
        );
    }

    #[test]
    fn a_file_with_a_problem_gives_the_problem_and_its_good_rows() {
        let (stubs, problems) = Stubs::none().with(&[("mixed.toml", MIXED)]);
        assert_eq!(stubs.rows().len(), 1);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].origin, "mixed.toml");
        assert!(matches!(
            problems[0].what,
            StubProblemKind::FlowIntoCallerPlace
        ));
    }

    #[test]
    fn the_same_files_in_another_order_give_equal_stubs_and_problems() {
        let files = [
            ("a.toml", MEMO),
            ("b.toml", MIXED),
            ("c.toml", WRAP),
            ("d.toml", "not toml ]["),
        ];
        let mut reversed = files;
        reversed.reverse();
        let (s1, p1) = Stubs::shipped().with(&files);
        let (s2, p2) = Stubs::shipped().with(&reversed);
        assert_eq!(s1, s2);
        assert_eq!(s1.digest(), s2.digest());
        assert_eq!(p1, p2);
    }

    #[test]
    fn the_digest_changes_with_one_sentence_and_between_none_and_shipped() {
        let changed = MEMO.replace("arg0 -> return", "arg1 -> return");
        let (a, _) = Stubs::none().with(&[("m.toml", MEMO)]);
        let (b, _) = Stubs::none().with(&[("m.toml", &changed)]);
        assert_ne!(a.digest(), b.digest());
        assert_ne!(Stubs::none().digest(), Stubs::shipped().digest());
        // a moved row is a different origin: one reload more, never one less
        let (c, _) = Stubs::none().with(&[("m.toml", &format!("\n{MEMO}"))]);
        assert_ne!(a.digest(), c.digest());
    }

    #[test]
    fn with_keeps_the_problems_of_every_file_sorted() {
        let bad = "format = 2\npackage = \"p\"\n";
        let (_, problems) =
            Stubs::none().with(&[("z.toml", bad), ("mixed.toml", MIXED), ("a.toml", bad)]);
        let origins: Vec<_> = problems.iter().map(|p| p.origin.as_str()).collect();
        assert_eq!(origins, ["a.toml", "mixed.toml", "z.toml"]);
    }

    #[test]
    fn the_report_names_what_this_version_does_not_read() {
        const BOTH: &str = "format = 1\npackage = \"p\"\n\n[[function]]\nmodule = \"p\"\nname = \"S.of()\"\nflow = [\"arg0 -> return\"]\nwraps = [\"return wraps arg0\"]\n\n[[function]]\nmodule = \"p\"\nname = \"bare\"\n";
        let (stubs, problems) = Stubs::none().with(&[("b.toml", BOTH)]);
        assert!(problems.is_empty());
        let report = stubs.report();
        assert_eq!(report.len(), 1);
        assert_eq!(report[0].origin, "b.toml");
        assert!(!report[0].shipped);
        assert_eq!(report[0].rows, 2);
        let unread: Vec<_> = report[0]
            .unread
            .iter()
            .map(|u| (u.line, u.name.as_str(), u.sentence.as_deref()))
            .collect();
        assert_eq!(
            unread,
            [
                (4, "S.of()", Some("arg0 -> return")),
                (4, "S.of()", Some("return wraps arg0")),
                (10, "bare", None),
            ]
        );
        assert!(Stubs::none().report().is_empty());
        let shipped = Stubs::shipped().report();
        assert!(shipped[0].shipped && shipped[0].rows > 0);
    }

    #[test]
    fn every_problem_kind_says_something() {
        let (_, problems) = Stubs::none().with(&[
            ("mixed.toml", MIXED),
            ("bad.toml", "format = 2\npackage = \"p\"\n"),
        ]);
        let said: Vec<String> = problems.iter().map(|p| p.what.to_string()).collect();
        assert!(said.iter().all(|s| s.len() > 20), "{said:?}");
    }
}
