//! A stub file's text → rows and problems. The file is read by `toml` into private structs that mirror it; every sentence is read by
//! `place::read`. A problem is data for the user, with the line and column it is at.

use serde::Deserialize;
use toml::Spanned;

use super::model::{
    Origin, Row, Sentence, Source, StubProblem, StubProblemKind, Target, TargetKind,
};
use super::place::{self, Field};

// 🦀 `deny_unknown_fields`: serde ignores a field it does not know unless told not to, so `flows = [...]` would read as a row with no
// sentence. `Spanned<T>` reads a `T` and keeps the byte range it was written at.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: Spanned<i64>,
    package: String,
    #[serde(default)]
    function: Vec<Spanned<RawRow>>,
    #[serde(default, rename = "type")]
    types: Vec<Spanned<RawRow>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRow {
    module: String,
    name: Spanned<String>,
    #[serde(default)]
    flow: Vec<Spanned<String>>,
    #[serde(default)]
    wraps: Vec<Spanned<String>>,
    #[serde(default)]
    keeps: Vec<Spanned<String>>,
}

/// The file being read: where a byte is, as a line and a column.
struct Text<'a> {
    origin: &'a str,
    text: &'a str,
}

impl Text<'_> {
    /// 1-based line and column of a byte offset; the column counts characters.
    fn locate(&self, pos: usize) -> (u32, u32) {
        let before = &self.text[..pos.min(self.text.len())];
        let line = before.matches('\n').count() + 1;
        let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
        (line as u32, column as u32)
    }

    fn problem(&self, pos: usize, what: StubProblemKind) -> StubProblem {
        let (line, column) = self.locate(pos);
        StubProblem {
            origin: self.origin.to_string(),
            line,
            column,
            what,
        }
    }

    /// A refused sentence. A grammar refusal is at the character it stopped at when the string is written as itself (no escape, one
    /// line, so what is between the quotes is the text the reader saw); every other refusal is at the opening quote.
    fn sentence_problem(&self, sentence: &Spanned<String>, what: StubProblemKind) -> StubProblem {
        let span = sentence.span();
        let pos = match what {
            StubProblemKind::NotASentence { offset } => {
                let written = &self.text[span.clone()];
                let inner = written.get(1..written.len().saturating_sub(1));
                if inner == Some(sentence.get_ref().as_str()) {
                    span.start + 1 + offset
                } else {
                    span.start
                }
            }
            _ => span.start,
        };
        self.problem(pos, what)
    }
}

/// Reads a stub file. A file that cannot be read gives one problem and no row; a row that cannot be read gives one problem and is
/// skipped whole, and the file's other rows are kept. Rows come out in the order written.
pub(crate) fn read(origin: &str, text: &str, source: Source) -> (Vec<Row>, Vec<StubProblem>) {
    let t = Text { origin, text };
    let file: File = match toml::from_str(text) {
        Ok(file) => file,
        Err(error) => {
            let pos = error.span().map_or(0, |span| span.start);
            let what = StubProblemKind::FileNotReadable {
                message: error.message().into(),
            };
            return (Vec::new(), vec![t.problem(pos, what)]);
        }
    };
    let format = *file.format.get_ref();
    if format != 1 {
        let what = StubProblemKind::UnsupportedFormat { found: format };
        return (Vec::new(), vec![t.problem(file.format.span().start, what)]);
    }

    let mut raw: Vec<(usize, TargetKind, RawRow)> = Vec::new();
    for (kind, list) in [
        (TargetKind::Function, file.function),
        (TargetKind::Type, file.types),
    ] {
        for entry in list {
            raw.push((entry.span().start, kind, entry.into_inner()));
        }
    }
    raw.sort_by_key(|(start, ..)| *start);

    let (mut rows, mut problems) = (Vec::new(), Vec::new());
    for (start, kind, row) in raw {
        match read_row(&t, &file.package, source, start, kind, row) {
            Ok(row) => rows.push(row),
            Err(problem) => problems.push(problem),
        }
    }
    (rows, problems)
}

fn read_row(
    t: &Text<'_>,
    package: &str,
    source: Source,
    start: usize,
    kind: TargetKind,
    raw: RawRow,
) -> Result<Row, StubProblem> {
    let Some((name, calls)) = split_name(raw.name.get_ref()) else {
        let what = StubProblemKind::BadRowName;
        return Err(t.problem(raw.name.span().start, what));
    };
    let target = Target {
        kind,
        package: package.into(),
        module: raw.module.into(),
        name,
        calls,
    };
    let origin = Origin {
        file: t.origin.into(),
        line: t.locate(start).0,
        source,
    };
    let mut row = Row {
        target,
        origin,
        flow: Vec::new(),
        wraps: Vec::new(),
        keeps: Vec::new(),
    };
    for (field, list) in [
        (Field::Flow, &raw.flow),
        (Field::Wraps, &raw.wraps),
        (Field::Keeps, &raw.keeps),
    ] {
        for sentence in list {
            match place::read(field, sentence.get_ref(), &row.target) {
                Ok(Sentence::Flow(flow)) => row.flow.push(flow),
                Ok(Sentence::Wraps(wraps)) => row.wraps.push(wraps),
                Ok(Sentence::Keeps(place)) => row.keeps.push(place),
                Err(what) => return Err(t.sentence_problem(sentence, what)),
            }
        }
    }
    Ok(row)
}

/// `segment ( "." segment )* ( "()" )*` into its segments and the number of `()`.
fn split_name(name: &str) -> Option<(Vec<Box<str>>, u32)> {
    let mut bare = name;
    let mut calls = 0;
    while let Some(before) = bare.strip_suffix("()") {
        bare = before;
        calls += 1;
    }
    let is_segment = |s: &str| {
        let mut chars = s.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
    };
    let segments: Vec<&str> = bare.split('.').collect();
    segments
        .iter()
        .all(|s| is_segment(s))
        .then(|| (segments.into_iter().map(Into::into).collect(), calls))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stubs::model::{Base, Plain, Step};
    use std::path::PathBuf;

    fn fixtures() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stubs")
    }

    fn load(path: &str) -> String {
        std::fs::read_to_string(fixtures().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    /// The name of a variant, with no `_` arm: a new variant does not compile until it is named here, and then it needs a fixture.
    fn variant_name(what: &StubProblemKind) -> &'static str {
        match what {
            StubProblemKind::FileNotReadable { .. } => "FileNotReadable",
            StubProblemKind::UnsupportedFormat { .. } => "UnsupportedFormat",
            StubProblemKind::BadRowName => "BadRowName",
            StubProblemKind::NotASentence { .. } => "NotASentence",
            StubProblemKind::ThisWithoutReceiver => "ThisWithoutReceiver",
            StubProblemKind::TypeRowBaseNotThis => "TypeRowBaseNotThis",
            StubProblemKind::OuterWithoutEarlierCall => "OuterWithoutEarlierCall",
            StubProblemKind::FlowIntoCallerPlace => "FlowIntoCallerPlace",
            StubProblemKind::KeyNotABareBase => "KeyNotABareBase",
            StubProblemKind::KeyInWrapsOrKeeps => "KeyInWrapsOrKeeps",
        }
    }

    const EVERY_VARIANT: [&str; 10] = [
        "FileNotReadable",
        "UnsupportedFormat",
        "BadRowName",
        "NotASentence",
        "ThisWithoutReceiver",
        "TypeRowBaseNotThis",
        "OuterWithoutEarlierCall",
        "FlowIntoCallerPlace",
        "KeyNotABareBase",
        "KeyInWrapsOrKeeps",
    ];

    #[test]
    fn every_problem_fixture_is_reported_where_it_says() {
        let mut files: Vec<_> = std::fs::read_dir(fixtures().join("parse"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        files.sort();
        let mut seen = std::collections::BTreeSet::new();
        for file in &files {
            let text = load(&format!("parse/{file}"));
            let expect = text
                .lines()
                .next()
                .and_then(|l| l.strip_prefix("# expect: "))
                .unwrap_or_else(|| panic!("{file}: no `# expect:` first line"));
            let (position, variant) = expect.split_once(' ').unwrap();
            let (line, column) = position.split_once(':').unwrap();
            let (_, problems) = read(file, &text, Source::User);
            assert_eq!(problems.len(), 1, "{file}: {problems:?}");
            let problem = &problems[0];
            assert_eq!(problem.origin, *file);
            assert_eq!(
                (problem.line.to_string(), problem.column.to_string()),
                (line.to_string(), column.to_string()),
                "{file}: {problem:?}"
            );
            assert_eq!(variant_name(&problem.what), variant, "{file}");
            // `name--case.toml` and `name.toml` are the fixtures of one variant; the name is the variant in kebab case
            let kebab = file.split("--").next().unwrap().trim_end_matches(".toml");
            let pascal: String = kebab
                .split('-')
                .map(|w| w[..1].to_uppercase() + &w[1..])
                .collect();
            assert_eq!(pascal, variant, "{file}: named after its variant");
            seen.insert(variant.to_string());
        }
        for variant in EVERY_VARIANT {
            assert!(seen.contains(variant), "no fixture for {variant}");
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_gives_no_row() {
        for file in ["file-not-readable", "unsupported-format"] {
            let (rows, problems) = read(file, &load(&format!("parse/{file}.toml")), Source::User);
            assert!(rows.is_empty() && problems.len() == 1, "{file}");
        }
    }

    #[test]
    fn one_bad_row_among_three() {
        let text = load("parse/flow-into-caller-place.toml");
        let (rows, problems) = read("f", &text, Source::User);
        assert_eq!(problems.len(), 1);
        let names: Vec<_> = rows.iter().map(|r| r.target.name[0].to_string()).collect();
        assert_eq!(names, ["a", "c"]);
        assert_eq!(rows[1].origin.line, 12, "the header of the third row");
    }

    #[test]
    fn a_column_counts_characters() {
        // `é` is two bytes: the column after it is one more than a byte count would say
        let text = "# é\nformat = 1\npackage = \"p\"\n[[function]]\nmodule = \"m\"\nname = \"fn\"\nflow = ['é -> return']\n";
        let (_, problems) = read("f", text, Source::User);
        assert_eq!((problems[0].line, problems[0].column), (7, 10));
    }

    #[test]
    fn the_rows_of_the_design_read() {
        let text = load("design-rows.toml");
        let (rows, problems) = read("design", &text, Source::Shipped);
        assert!(problems.is_empty(), "{problems:?}");
        // (kind, module, name, calls, header line, sentences: flow / wraps / keeps)
        type Want<'a> = (TargetKind, &'a str, &'a [&'a str], u32, u32, [usize; 3]);
        let expected: [Want; 13] = [
            (TargetKind::Function, "react", &["memo"], 0, 4, [1, 0, 0]),
            (
                TargetKind::Function,
                "react",
                &["forwardRef"],
                0,
                9,
                [0, 1, 0],
            ),
            (
                TargetKind::Function,
                "effect/Effect",
                &["gen"],
                0,
                14,
                [1, 0, 0],
            ),
            (
                TargetKind::Function,
                "effect/Effect",
                &["sync"],
                0,
                19,
                [1, 0, 0],
            ),
            (
                TargetKind::Function,
                "effect/Context",
                &["Service", "of"],
                0,
                24,
                [1, 0, 0],
            ),
            (
                TargetKind::Function,
                "zustand",
                &["create"],
                1,
                29,
                [4, 0, 0],
            ),
            (
                TargetKind::Function,
                "@tanstack/react-query",
                &["useMutation"],
                0,
                39,
                [0, 1, 0],
            ),
            (
                TargetKind::Function,
                "effect/Layer",
                &["effect"],
                0,
                44,
                [1, 0, 0],
            ),
            (
                TargetKind::Function,
                "effect/Layer",
                &["effect"],
                1,
                49,
                [1, 0, 0],
            ),
            (
                TargetKind::Type,
                "effect/Context",
                &["Key"],
                0,
                54,
                [1, 0, 0],
            ),
            (
                TargetKind::Function,
                "react",
                &["createContext"],
                0,
                59,
                [1, 0, 0],
            ),
            (
                TargetKind::Function,
                "react",
                &["useContext"],
                0,
                64,
                [1, 0, 0],
            ),
            (
                TargetKind::Function,
                "react",
                &["noSentence"],
                0,
                69,
                [0, 0, 0],
            ),
        ];
        assert_eq!(rows.len(), expected.len());
        for (row, (kind, module, name, calls, line, counts)) in rows.iter().zip(expected) {
            let t = &row.target;
            assert_eq!((t.kind, &*t.module, t.calls), (kind, module, calls));
            assert_eq!(&*t.package, "design");
            let segments: Vec<&str> = t.name.iter().map(|s| &**s).collect();
            assert_eq!(segments, name);
            assert_eq!(row.origin.line, line, "{name:?}");
            assert_eq!(row.origin.source, Source::Shipped);
            assert_eq!(&*row.origin.file, "design");
            assert_eq!(
                [row.flow.len(), row.wraps.len(), row.keeps.len()],
                counts,
                "{name:?}"
            );
        }
        // one row's sentences by hand: the key write of `Layer.effect(Key, program)`
        let bind = &rows[7].flow[0];
        assert_eq!(bind.from.base, Base::Plain(Plain::Arg(1)));
        assert_eq!(bind.from.steps, [Step::Result]);
        assert_eq!(bind.to.base, Base::Key(Plain::Arg(0)));
        // and the order of a row's sentences is the order written
        let create = &rows[5].flow;
        assert_eq!(create[3].to.steps[0], Step::Member("getState".into()));
        assert_eq!(create[2].from.base, Base::Plain(Plain::Return));
    }

    #[test]
    fn the_package_of_the_file_is_the_package_of_its_rows() {
        let (rows, problems) = read("lib", &load("design-lib.toml"), Source::User);
        assert!(problems.is_empty());
        assert_eq!(&*rows[0].target.package, "typescript:lib");
        assert_eq!(rows[0].target.name.len(), 2);
        assert_eq!(rows[0].keeps.len(), 1);
        assert_eq!(rows[0].origin.source, Source::User);
    }
}
