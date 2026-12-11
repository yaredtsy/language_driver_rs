//! `typescript-cli stubs check` and `--stubs` / `--no-shipped-stubs` (S1 step 4, complete in S2 step 5: the project is opened and each row says what it found),
//! and nothing reads a row in a request yet, so `calls` prints the same with or without them.
//!
//! The commands run in the crate's folder with a relative path, so an origin in a snapshot is `tests/fixtures/stubs/two/b-bad.toml`, not a machine's path.
//! `tests/fixtures/stubs/two/` holds one good file and one with a row that is refused. The expected text in `tests/snapshots/stubs/` was read by a person.

use std::path::PathBuf;
use std::process::{Command, Output};

const TWO: &str = "tests/fixtures/stubs/two";
/// A project that opens: `stubs check` loads it now (S2 step 5). The files of `two/` name libraries it does not have, so their rows are idle.
const SCENARIO: &str = "../../../../scenarios/two-callers/typescript";
/// The fixture of `Sem::matched`'s tests, in the analysis crate: every state of a row, a clash, a user row over a shipped one.
const MATCH: &str = "../typescript-analysis/tests/fixtures/stubs/match";

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_typescript-cli"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap()
}

fn snapshot(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/snapshots/stubs")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[test]
fn check_reads_the_shipped_files_and_both_of_the_folder() {
    let out = run(&["stubs", "check", SCENARIO, "main.ts", "--stubs", TWO]);
    assert_eq!(text(&out.stdout), snapshot("check-two.stdout"));
    assert_eq!(text(&out.stderr), "");
    assert_eq!(out.status.code(), Some(1), "a file has a problem");
}

#[test]
fn no_shipped_stubs_drops_the_shipped_lines() {
    let out = run(&[
        "stubs",
        "check",
        SCENARIO,
        "main.ts",
        "--stubs",
        TWO,
        "--no-shipped-stubs",
    ]);
    let stdout = text(&out.stdout);
    assert_eq!(stdout, snapshot("check-two-no-shipped.stdout"));
    assert!(!stdout.contains("(shipped)"));
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn check_with_no_problem_exits_0() {
    let out = run(&["stubs", "check", SCENARIO, "main.ts"]);
    assert_eq!(text(&out.stdout), snapshot("check-shipped.stdout"));
    assert_eq!(out.status.code(), Some(0));
    let none = run(&["stubs", "check", SCENARIO, "main.ts", "--no-shipped-stubs"]);
    assert_eq!(text(&none.stdout), "");
    assert_eq!(none.status.code(), Some(0));
}

#[test]
fn a_folder_given_with_a_trailing_slash_prints_one_slash() {
    let slashed = format!("{TWO}/");
    let out = run(&[
        "stubs",
        "check",
        SCENARIO,
        "main.ts",
        "--stubs",
        &slashed,
        "--no-shipped-stubs",
    ]);
    let stdout = text(&out.stdout);
    assert!(
        stdout.contains("tests/fixtures/stubs/two/a-good.toml"),
        "{stdout}"
    );
    assert!(!stdout.contains("two//"), "{stdout}");
    assert_eq!(stdout, snapshot("check-two-no-shipped.stdout"));
}

#[test]
fn a_missing_folder_is_said_on_stderr_and_the_others_are_still_read() {
    let out = run(&[
        "stubs",
        "check",
        SCENARIO,
        "main.ts",
        "--stubs",
        "tests/fixtures/stubs/missing",
        "--stubs",
        TWO,
        "--no-shipped-stubs",
    ]);
    let stderr = text(&out.stderr);
    assert!(
        stderr.starts_with("cannot read tests/fixtures/stubs/missing: "),
        "{stderr}"
    );
    assert_eq!(stderr.lines().count(), 1);
    assert_eq!(text(&out.stdout), snapshot("check-two-no-shipped.stdout"));
    assert_eq!(out.status.code(), Some(1));

    let only = run(&[
        "stubs",
        "check",
        SCENARIO,
        "main.ts",
        "--stubs",
        "tests/fixtures/stubs/missing",
        "--no-shipped-stubs",
    ]);
    assert_eq!(text(&only.stdout), "");
    assert_eq!(only.status.code(), Some(1), "unreadable alone is a problem");
}

#[test]
fn calls_prints_the_same_with_stubs_and_says_the_problem_on_stderr() {
    let scenario = "../../../../scenarios/two-callers/typescript";
    let base = ["calls", scenario, "main.ts", "--entry", "main"];
    let without = run(&base);
    assert!(without.status.success());
    assert_eq!(text(&without.stderr), "");

    let mut with = base.to_vec();
    with.extend(["--stubs", TWO]);
    let with = run(&with);
    assert!(with.status.success());
    assert_eq!(with.stdout, without.stdout);
    assert_eq!(text(&with.stderr), snapshot("calls-two.stderr"));

    let mut off = base.to_vec();
    off.push("--no-shipped-stubs");
    let off = run(&off);
    assert_eq!(off.stdout, without.stdout, "no row is read yet");
    assert_eq!(text(&off.stderr), "");
}

#[test]
fn every_other_command_refuses_the_stub_flags() {
    for args in [
        &["outline", "x.ts", "--no-shipped-stubs"][..],
        &["outline", "x.ts", "--stubs", TWO],
        &["files", ".", "x.ts", "--stubs", TWO],
        &["stubs", "other", ".", "x.ts", "--no-shipped-stubs"],
    ] {
        let out = run(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(
            text(&out.stderr).contains("belong to `calls`, `stubs check` and `stubs missing`")
                || args[1] == "other"
        );
    }
}

#[test]
fn stub_flags_belong_to_calls_and_stubs_check() {
    let out = run(&["files", ".", "x.ts", "--no-shipped-stubs"]);
    assert_eq!(out.status.code(), Some(2));
    let out = run(&["stubs", "check", SCENARIO, "main.ts", "--stubs"]);
    assert_eq!(
        out.status.code(),
        Some(2),
        "a flag with no folder is a usage error"
    );
}

/// Every state of a row, a clash and a user row over a shipped one, on the analysis crate's `match` fixture. Exit 1: user rows are broken.
#[test]
fn check_on_the_match_fixture_says_every_state() {
    let stubs = format!("{MATCH}/stubs");
    let out = run(&["stubs", "check", MATCH, "src/main.ts", "--stubs", &stubs]);
    assert_eq!(text(&out.stdout), snapshot("check-match.stdout"));
    assert_eq!(text(&out.stderr), "");
    assert_eq!(out.status.code(), Some(1), "a user row is broken");
}

/// A project that does not open is the open error on stderr, exit 1, and nothing on stdout.
#[test]
fn a_project_that_does_not_open_is_an_error() {
    let out = run(&["stubs", "check", SCENARIO, "nowhere.ts"]);
    assert_eq!(text(&out.stdout), "");
    assert_eq!(text(&out.stderr), "nowhere.ts: no such file\n");
    assert_eq!(out.status.code(), Some(1));
}

/// `stubs missing` on the analysis crate's `missing` fixture, with its user row (`written`, so it is not listed) and without the shipped rows. Exit 0.
#[test]
fn missing_lists_what_no_row_describes() {
    let missing = "../typescript-analysis/tests/fixtures/stubs/missing";
    let stubs = format!("{missing}/stubs");
    let out = run(&[
        "stubs",
        "missing",
        missing,
        "src/main.ts",
        "--stubs",
        &stubs,
        "--no-shipped-stubs",
    ]);
    assert_eq!(text(&out.stdout), snapshot("missing.stdout"));
    assert_eq!(text(&out.stderr), "");
    assert_eq!(out.status.code(), Some(0));
}
