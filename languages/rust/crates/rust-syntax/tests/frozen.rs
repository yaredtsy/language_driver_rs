//! Names do not move (RS1 §9.3, D74). `tests/frozen/` holds, for every fixture, the (qualname, occurrence, kind, range, marker) of each
//! def as the outline gave them **before an `impl` block was a def**. The outline without its impl defs must still be that.
//!
//! The files were written from the code before the change and are not rewritten from a later one: there is no bless switch here, on
//! purpose. A new fixture gets its file by hand, a row per def that is not an impl.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use rust_syntax::{Def, DefKind, Edition, MarkerStyle, Outline, occurrences, outline};

fn outline_2024(text: &str) -> Outline {
    outline(text, Edition::E2024, MarkerStyle::docstring("ID"))
}

/// Every def that is not an `impl` block, with the occurrence it has among **all** the defs of the file: what a stored key holds.
fn without_impls(outline: &Outline) -> Vec<(&Def, u16)> {
    outline
        .defs
        .iter()
        .zip(occurrences(outline))
        .filter(|(def, _)| def.kind != DefKind::Other("impl".to_owned()))
        .collect()
}

fn frozen_text(outline: &Outline) -> String {
    without_impls(outline)
        .into_iter()
        .map(|(def, occurrence)| {
            format!(
                "{:?} {} #{occurrence} [{}..{}] marker={:?}\n",
                def.kind, def.qualname, def.range.start, def.range.end, def.marker
            )
        })
        .collect()
}

fn files(dir: &str) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot read {dir}: {e}"))
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .collect();
    paths.sort();
    paths
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name().unwrap().to_str().unwrap().to_owned()
}

#[test]
fn the_outline_without_impls_is_the_frozen_one() {
    let fixtures = files("tests/fixtures");
    assert!(fixtures.len() >= 80, "{} fixtures", fixtures.len());
    for path in &fixtures {
        let name = file_name(path);
        let text = fs::read_to_string(path).unwrap();
        let frozen = format!("tests/frozen/{name}.names");
        let want = fs::read_to_string(&frozen).unwrap_or_else(|e| panic!("{frozen}: {e}"));
        assert_eq!(
            frozen_text(&outline_2024(&text)),
            want,
            "{name}: a def's name, occurrence, kind, range or marker moved"
        );
    }
    // a frozen file whose fixture is gone holds nothing
    assert_eq!(
        files("tests/frozen").len(),
        fixtures.len(),
        "tests/frozen and tests/fixtures do not pair up"
    );
}

/// The repo's own sources change, so nothing of theirs is frozen. What must hold: with the impl defs taken out, (qualname, occurrence)
/// still names one def per file, and the occurrences of a name still count from 0 with no gap: an impl that took a name of another def
/// would leave one.
#[test]
fn without_impls_the_cores_own_names_are_unique_and_counted_from_zero() {
    let mut seen_files = 0;
    let mut defs = 0;
    for path in files("../../../../core/analyzer-core/src") {
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let outline = outline_2024(&fs::read_to_string(&path).unwrap());
        let mut next: BTreeMap<&str, u16> = BTreeMap::new();
        for (def, occurrence) in without_impls(&outline) {
            let want = next.entry(def.qualname.as_str()).or_insert(0);
            assert_eq!(occurrence, *want, "{}: {}", path.display(), def.qualname);
            *want += 1;
            defs += 1;
        }
        seen_files += 1;
    }
    // a guard against a path that stopped pointing at the files: an empty loop proves nothing
    assert!(
        seen_files >= 5 && defs >= 100,
        "{seen_files} files, {defs} defs"
    );
}
