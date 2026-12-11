//! `Project::stubs_report` (S2 step 5): what each row found in the loaded program, as owned data. The `match` fixture holds a package `lib` under
//! `node_modules/`; the rows below are written in the test, so their `package` is the one the case needs.

use std::path::{Path, PathBuf};

use typescript_analysis::{Project, StubReport, StubState, Stubs};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stubs/match")
}

/// One user file with one row about `lib/Unused`, a module that is on disk and that nothing imports.
fn unused_row(package: &str) -> Stubs {
    let text = format!(
        "format = 1\npackage = \"{package}\"\n\n[[function]]\nmodule = \"lib/Unused\"\nname = \"x\"\nflow = [\"arg0 -> return\"]\n"
    );
    let (stubs, problems) = Stubs::none().with(&[("u.toml", &text)]);
    assert!(problems.is_empty(), "{problems:?}");
    stubs
}

fn report(stubs: Stubs) -> StubReport {
    Project::open_with(&fixture(), Path::new("src/main.ts"), stubs)
        .unwrap()
        .stubs_report()
}

fn only_why(report: &StubReport) -> &str {
    match &report.files[0].rows[0].state {
        StubState::Idle { why } => why,
        other => panic!("not idle: {other:?}"),
    }
}

#[test]
fn an_idle_row_whose_package_has_other_files_in_the_program_says_so() {
    let report = report(unused_row("lib"));
    let why = only_why(&report);
    assert!(
        why.starts_with(
            "the module \"lib/Unused\" is the file node_modules/lib/Unused.d.ts, which this program does not hold; "
        ),
        "{why}"
    );
    // `index`, `Tools`, `Hidden` and `Shared` are the files of `lib` the program holds; `Unused` is on disk and not loaded
    assert!(
        why.ends_with(
            "; 4 other files of the package \"lib\" are in this program: a row names the module that declares its function"
        ),
        "{why}"
    );
}

#[test]
fn a_package_with_no_file_in_the_program_and_the_bundled_libraries_keep_the_short_reason() {
    // `match` has no folder under `node_modules/`
    let short = report(unused_row("match"));
    assert!(!only_why(&short).contains("other files"), "{short:?}");
    // the name of the bundled libraries is never a package to look for
    let bundled = report(unused_row("typescript:lib"));
    assert!(!only_why(&bundled).contains("other files"), "{bundled:?}");
}

#[test]
fn asking_twice_gives_equal_reports_in_the_order_stubs_check_prints() {
    let text = std::fs::read_to_string(fixture().join("stubs/rows.toml")).unwrap();
    let (stubs, problems) = Stubs::shipped().with(&[("rows.toml", &text)]);
    assert!(problems.is_empty(), "{problems:?}");
    let project = Project::open_with(&fixture(), Path::new("src/main.ts"), stubs).unwrap();
    let first = project.stubs_report();
    let second = project.stubs_report();
    assert_eq!(first, second);
    // shipped files first, then the user's; the rows of each in line order
    assert!(first.files[0].shipped && !first.files[1].shipped);
    for file in &first.files {
        assert!(file.rows.windows(2).all(|w| w[0].line < w[1].line));
    }
    // two spellings of one declaration: the first line is the one used
    assert_eq!(first.clashes.len(), 1);
    assert_eq!(
        first.clashes[0].rows,
        [("rows.toml".to_owned(), 5), ("rows.toml".to_owned(), 10)]
    );
}

/// The declarations of most packages are under `node_modules/@types/<package>/`: they count as the package's files.
#[test]
fn files_under_at_types_count_for_the_package_and_one_file_is_singular() {
    // `react` is only in the program as `@types/react`, one file; its row names a module that resolves to nothing
    let text = "format = 1\npackage = \"react\"\n\n[[function]]\nmodule = \"react/not-there\"\nname = \"x\"\nflow = [\"arg0 -> return\"]\n";
    let (stubs, problems) = Stubs::none().with(&[("r.toml", text)]);
    assert!(problems.is_empty(), "{problems:?}");
    let report = report(stubs);
    assert!(
        only_why(&report).ends_with(
            "; 1 other file of the package \"react\" is in this program: a row names the module that declares its function"
        ),
        "{report:?}"
    );
}
