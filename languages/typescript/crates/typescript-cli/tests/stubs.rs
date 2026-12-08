//! `typescript-cli stubs check` and `--stubs` / `--no-shipped-stubs` (S1 step 4): stub files are read and reported, and nothing reads a row yet, so
//! `calls` prints the same with or without them.
//!
//! The commands run in the crate's folder with a relative path, so an origin in a snapshot is `tests/fixtures/stubs/two/b-bad.toml`, not a machine's path.
//! `tests/fixtures/stubs/two/` holds one good file and one with a row that is refused. The expected text in `tests/snapshots/stubs/` was read by a person.

use std::path::PathBuf;
use std::process::{Command, Output};

const TWO: &str = "tests/fixtures/stubs/two";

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
    let out = run(&["stubs", "check", ".", "x.ts", "--stubs", TWO]);
    assert_eq!(text(&out.stdout), snapshot("check-two.stdout"));
    assert_eq!(text(&out.stderr), "");
    assert_eq!(out.status.code(), Some(1), "a file has a problem");
}

#[test]
fn no_shipped_stubs_drops_the_shipped_lines() {
    let out = run(&[
        "stubs",
        "check",
        ".",
        "x.ts",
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
    let out = run(&["stubs", "check", ".", "x.ts"]);
    assert_eq!(text(&out.stdout), snapshot("check-shipped.stdout"));
    assert_eq!(out.status.code(), Some(0));
    let none = run(&["stubs", "check", ".", "x.ts", "--no-shipped-stubs"]);
    assert_eq!(text(&none.stdout), "");
    assert_eq!(none.status.code(), Some(0));
}

#[test]
fn a_missing_folder_is_said_on_stderr_and_the_others_are_still_read() {
    let out = run(&[
        "stubs",
        "check",
        ".",
        "x.ts",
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
        ".",
        "x.ts",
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
            text(&out.stderr).contains("belong to `calls` and `stubs check`") || args[1] == "other"
        );
    }
}

#[test]
fn stub_flags_belong_to_calls_and_stubs_check() {
    let out = run(&["files", ".", "x.ts", "--no-shipped-stubs"]);
    assert_eq!(out.status.code(), Some(2));
    let out = run(&["stubs", "check", ".", "x.ts", "--stubs"]);
    assert_eq!(
        out.status.code(),
        Some(2),
        "a flag with no folder is a usage error"
    );
}
