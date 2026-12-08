//! `typescript-cli calls … --repeat N`: the same request asked N times of one `Session`, to measure the warm request (C-close).
//!
//! Every run is the scenario `straight-line` with the context layer on (the default), so the first request builds tables and a warm one has some to
//! reuse: that is the case the flag is for.

use std::path::PathBuf;
use std::process::{Command, Output};

/// `typescript-cli calls <straight-line>/typescript main.ts --entry main <flags>`.
fn calls(flags: &[&str]) -> Output {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../scenarios/straight-line/typescript");
    Command::new(env!("CARGO_BIN_EXE_typescript-cli"))
        .arg("calls")
        .arg(dir)
        .args(["main.ts", "--entry", "main"])
        .args(flags)
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).unwrap()
}

/// The `again …` lines of a `--timing` run, in order.
fn again_lines(text: &str) -> Vec<&str> {
    text.lines().filter(|l| l.starts_with("again ")).collect()
}

#[test]
fn repeat_3_with_timing_says_two_later_requests_and_prints_the_first_answer() {
    let plain = calls(&[]);
    let repeated = calls(&["--timing", "--repeat", "3"]);
    assert_eq!(stdout(&repeated), stdout(&plain));
    let text = stderr(&repeated);
    let lines = again_lines(&text);
    assert_eq!(lines.len(), 2, "{text}");
    for (line, request) in lines.iter().zip(["2", "3"]) {
        // `again <i>: graph <ms> ms, tables <k>`
        let rest = line
            .strip_prefix(&format!("again {request}: graph "))
            .unwrap_or_else(|| panic!("{line}"));
        let (ms, tables) = rest
            .split_once(" ms, tables ")
            .unwrap_or_else(|| panic!("{line}"));
        assert!(ms.parse::<u128>().is_ok(), "{line}");
        assert!(tables.parse::<u64>().is_ok(), "{line}");
    }
    // the `open … ms, graph … ms` line is the first request's and comes first
    assert!(text.starts_with("open "), "{text}");
}

#[test]
fn repeat_1_and_no_flag_are_byte_identical() {
    let none = calls(&[]);
    let one = calls(&["--repeat", "1"]);
    assert_eq!(one.stdout, none.stdout);
    assert_eq!(one.stderr, none.stderr);
    // and with `--timing` there is no later request to say
    let timed = calls(&["--timing", "--repeat", "1"]);
    assert!(again_lines(&stderr(&timed)).is_empty());
    // without `--timing`, a repeat says nothing either
    let quiet = calls(&["--repeat", "3"]);
    assert_eq!(quiet.stdout, none.stdout);
    assert_eq!(quiet.stderr, none.stderr);
}

#[test]
fn a_repeat_that_is_not_a_whole_number_from_one_is_a_usage_error() {
    let hint = "--repeat needs a whole number, 1 or more";
    for (value, message) in [
        (Some("0"), format!("{hint}, not `0`\n")),
        (Some("x"), format!("{hint}, not `x`\n")),
        (Some("-1"), format!("{hint}, not `-1`\n")),
        (None, format!("{hint}\n")),
    ] {
        let flags: Vec<&str> = ["--repeat"].into_iter().chain(value).collect();
        let out = calls(&flags);
        let text = stderr(&out);
        assert_eq!(out.status.code(), Some(2), "{flags:?}: {text}");
        assert!(out.stdout.is_empty(), "{flags:?}");
        assert!(text.starts_with(&message), "{flags:?}: {text}");
        assert!(text.contains("usage: typescript-cli"), "{flags:?}: {text}");
    }
}

#[test]
fn the_help_text_names_the_flag() {
    let out = Command::new(env!("CARGO_BIN_EXE_typescript-cli"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("[--repeat <n>]"));
}

/// The measure assumes the session keeps the body tables, so a warm request builds none. The first request has to have built some, or this proves nothing.
#[test]
fn a_warm_request_builds_no_table() {
    let out = calls(&["--timing", "--repeat", "3"]);
    let text = stderr(&out);
    let first = text.lines().next().unwrap();
    let built = first
        .split(", tables ")
        .nth(1)
        .and_then(|rest| rest.split(',').next())
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or_else(|| panic!("the first request built no table: {first}"));
    assert!(built > 0, "{first}");
    for line in again_lines(&text) {
        assert!(line.ends_with(", tables 0"), "{line}");
    }
}
