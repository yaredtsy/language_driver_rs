//! `Project::stubs_missing` (S2 step 6) on `tests/fixtures/stubs/missing`: one library function for each case of the command. The package `pkg` hides its
//! `internal/` folder by `exports` and re-exports `hidden` from it; the package `other` has a function whose result type is declared in a file nothing exports.

use std::path::{Path, PathBuf};

use typescript_analysis::{MissingStub, Project, StubState, Stubs};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stubs/missing")
}

/// The fixture's one user row (`written`), without the shipped rows.
fn stubs() -> Stubs {
    let text = std::fs::read_to_string(fixture().join("stubs/written.toml")).unwrap();
    let (stubs, problems) = Stubs::none().with(&[("stubs/written.toml", &text)]);
    assert!(problems.is_empty(), "{problems:?}");
    stubs
}

fn project(stubs: Stubs) -> Project {
    Project::open_with(&fixture(), Path::new("src/main.ts"), stubs).unwrap()
}

/// (module, name, sites, given a function, value used, no module a row can name), in the order the command prints.
fn summary(missing: &[MissingStub]) -> Vec<(&str, &str, u32, u32, u32, bool)> {
    missing
        .iter()
        .map(|m| {
            (
                m.module.as_str(),
                m.name.as_str(),
                m.sites,
                m.given_function,
                m.value_used,
                m.no_module,
            )
        })
        .collect()
}

#[test]
fn each_case_is_listed_or_left_out_as_it_says() {
    let missing = project(stubs()).stubs_missing();
    // F `configure` (two sites), F `Svc.of`, N `register`, C `build`, M `open`; `hidden` is reached through the package's main module; `make`'s result has a member
    // read (M); `Thing.run` is declared in a file no module names. 6c: `rns useThing` (declared `R.useThing` under `export =`), `ren run` and `ren catch` (exported
    // under another name, one a keyword), `b deep` (declared in `a`, which only `b` can import), `amb on` (an ambient `declare module`). 6d: `pkgc b2` (a chunk module `pkgc/dist/chunk` exports it as `l`, the main module as `b2`: the plain name in a later module beats the renamed one in an earlier). Left out: `written` (a row),
    // `ident` (class 1), `datum` (data only).
    assert_eq!(
        summary(&missing),
        [
            ("pkg", "configure", 2, 2, 0, false),
            ("amb", "on", 1, 1, 0, false),
            ("b", "deep", 1, 1, 0, false),
            (
                "node_modules/other/internal/secret.d.ts",
                "Thing.run",
                1,
                1,
                0,
                true
            ),
            ("other", "make", 1, 0, 1, false),
            ("pkg", "Svc.of", 1, 1, 0, false),
            ("pkg", "build", 1, 0, 1, false),
            ("pkg", "hidden", 1, 1, 0, false),
            ("pkg", "open", 1, 0, 1, false),
            ("pkg", "register", 1, 1, 0, false),
            ("pkgc", "b2", 1, 1, 0, false),
            ("ren", "catch", 1, 1, 0, false),
            ("ren", "run", 1, 1, 0, false),
            ("rns", "useThing", 1, 1, 0, false),
        ]
    );
    // without the user's row the function it describes is listed as well
    let without = project(Stubs::none()).stubs_missing();
    assert!(without.iter().any(|m| m.name == "written"));
    assert_eq!(without.len(), missing.len() + 1);
}

#[test]
fn asking_twice_gives_equal_lists() {
    let project = project(stubs());
    assert_eq!(project.stubs_missing(), project.stubs_missing());
}

/// The module and the name printed are the ones `stubs check` reads: a row written from a printed line is matched to the declaration of that line. (The two
/// are two copies of one rule, and this is what keeps them one.) A line printed with a path has no row to write.
#[test]
fn every_printed_line_is_a_row_that_matches_its_declaration() {
    let project = project(Stubs::none());
    let missing = project.stubs_missing();
    let mut text = String::from("format = 1\npackage = \"x\"\n");
    let named: Vec<&MissingStub> = missing.iter().filter(|m| !m.no_module).collect();
    assert!(named.len() >= 6, "{missing:?}");
    for m in &named {
        text.push_str(&format!(
            "\n[[function]]\nmodule = \"{}\"\nname = \"{}\"\nflow = [\"arg0 -> return\"]\n",
            m.module, m.name
        ));
    }
    let (stubs, problems) = Stubs::none().with(&[("rows.toml", &text)]);
    assert!(problems.is_empty(), "{problems:?}");
    let report = Project::open_with(&fixture(), Path::new("src/main.ts"), stubs)
        .unwrap()
        .stubs_report();
    let rows = &report.files[0].rows;
    assert_eq!(rows.len(), named.len());
    // the rows are in line order, which is the order they were written in
    for (row, m) in rows.iter().zip(&named) {
        match &row.state {
            StubState::Matched { declarations } => assert!(
                declarations.contains(&m.declaration),
                "{} {}: {declarations:?} does not hold {:?}",
                m.module,
                m.name,
                m.declaration
            ),
            other => panic!("{} {}: {other:?}", m.module, m.name),
        }
    }
}
