//! `typescript-cli files <dir> <file>` on the analysis crate's fixture projects: the output is what a person reads to see which config was chosen.

use std::path::PathBuf;
use std::process::{Command, Output};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../typescript-analysis/tests/fixtures")
        .join(name)
}

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_typescript-cli"))
        .args(args)
        .output()
        .unwrap()
}

fn files(fixture_name: &str, file: &str) -> Output {
    cli(&["files", fixture(fixture_name).to_str().unwrap(), file])
}

const WATCHED: &str = "  **/tsconfig*.json
  **/jsconfig.json
  **/package.json
  **/package-lock.json
  **/npm-shrinkwrap.json
  **/yarn.lock
  **/pnpm-lock.yaml
  **/bun.lock
  **/bun.lockb
";

#[test]
fn a_solution_config_shows_the_referenced_config_that_was_chosen() {
    let out = files("solution", "src/main.ts");
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!(
            "config: tsconfig.app.json
files (2):
  src/main.ts
  src/util.ts
declaration files (0):
environment inputs (9):
{WATCHED}"
        )
    );
}

#[test]
fn a_folder_with_no_config_says_it_is_inferred() {
    let out = files("plain-js", "index.js");
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        stdout.starts_with("config: (inferred project)\nfiles (2):\n  index.js\n  lib/util.js\n"),
        "{stdout}"
    );
}

#[test]
fn declaration_files_and_an_extended_config_are_listed() {
    let out = files("with-node-modules", "src/main.ts");
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        stdout.contains("declaration files (1):\n  src/types.d.ts\n"),
        "{stdout}"
    );
    let out = files("extends", "src/main.ts");
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.ends_with("  config/shared.json\n"), "{stdout}");
}

#[test]
fn a_file_no_config_holds_says_which_config_left_it_out_and_exits_1() {
    let out = files("excluded-file", "b.ts");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "b.ts: tsconfig.json does not include the file\n"
    );
    assert!(out.stdout.is_empty());
}

#[test]
fn a_missing_file_exits_1_and_wrong_arguments_exit_2() {
    assert_eq!(files("solution", "src/gone.ts").status.code(), Some(1));
    assert_eq!(cli(&["files", "only-one-argument"]).status.code(), Some(2));
    assert_eq!(cli(&[]).status.code(), Some(2));
}

#[test]
fn outline_still_works() {
    let file = fixture("three-files").join("src/util.ts");
    let out = cli(&["outline", file.to_str().unwrap()]);
    assert!(out.status.success());
    assert!(String::from_utf8(out.stdout).unwrap().contains("double"));
}

fn scenario(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../scenarios")
        .join(name)
        .join("typescript")
}

fn calls(dir: &std::path::Path, file: &str, rest: &[&str]) -> Output {
    let mut args = vec!["calls", dir.to_str().unwrap(), file];
    args.extend_from_slice(rest);
    cli(&args)
}

#[test]
fn calls_prints_the_tree_and_then_the_breakdown() {
    let out = calls(&scenario("straight-line"), "main.ts", &["--entry", "main"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "main
  fetch
    parse
  transform
  store

breakdown:
  edges: 4 call, 0 construct, 0 external, 0 unresolved
  contexts 5, bodies walked 5, summaries reused 0
  cuts in the graph: none
"
    );
}

#[test]
fn calls_says_why_edges_are_unresolved_in_the_breakdown() {
    let out = calls(&fixture("resolve"), "src/main.ts", &["--entry", "callers"]);
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        stdout.contains(
            "  unresolved by reason:
    any_or_untyped: 2
    computed_name: 1
    function_typed_value: 3
"
        ),
        "{stdout}"
    );
}

#[test]
fn an_entry_that_matches_several_defs_lists_them_and_exits_2_and_never_picks_the_first() {
    let out = calls(&fixture("entries"), "src/main.ts", &["--entry", "Box.size"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("`Box.size` matches 2 defs"), "{stderr}");
    assert!(stderr.contains("#0  Method  14:3"), "{stderr}");
    assert!(stderr.contains("#1  Method  17:3"), "{stderr}");
    assert!(stderr.contains("--id"), "{stderr}");
}

#[test]
fn id_picks_the_def_that_carries_the_marker() {
    let dir = fixture("resolve");
    let out = calls(
        &dir,
        "src/lib.ts",
        &["--entry", "plain", "--id", "PLAIN-0001"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .starts_with("plain\n")
    );
    // a marker the def does not carry is not found, not guessed
    let wrong = calls(&dir, "src/lib.ts", &["--entry", "plain", "--id", "OTHER"]);
    assert_eq!(wrong.status.code(), Some(1));
    assert!(
        String::from_utf8(wrong.stderr)
            .unwrap()
            .contains("no def `plain` carries ID: OTHER")
    );
}

#[test]
fn calls_exits_1_for_a_def_that_is_not_there_and_2_for_wrong_arguments() {
    let dir = fixture("resolve");
    assert_eq!(
        calls(&dir, "src/main.ts", &["--entry", "nope"])
            .status
            .code(),
        Some(1)
    );
    assert_eq!(
        calls(&dir, "src/gone.ts", &["--entry", "callers"])
            .status
            .code(),
        Some(1)
    );
    // no `--entry` is the file's own code now (file_entry.rs); two outputs at once is still wrong
    assert_eq!(
        calls(&dir, "src/main.ts", &["--graph", "--wire"])
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn graph_prints_the_graph_and_keeps_the_breakdown_off_stdout() {
    let out = calls(
        &scenario("straight-line"),
        "main.ts",
        &["--entry", "main", "--graph"],
    );
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.starts_with("Graph {"), "{stdout}");
    assert!(!stdout.contains("breakdown:"));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("breakdown:")
    );
}

#[test]
fn wire_prints_the_wire_with_the_prefixes_it_was_given() {
    let out = calls(
        &fixture("resolve"),
        "src/main.ts",
        &[
            "--entry",
            "callers",
            "--wire",
            "--function-prefix",
            "F/",
            "--class-prefix",
            "C/",
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    // the wire alone on stdout, so it can be read as it is: JSON, a marked def with its prefix, an unmarked one with an empty id
    let wire: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(wire["target_qname"], "callers");
    let child = |name: &str| {
        wire["children"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["target_qname"] == name)
            .unwrap()
            .clone()
    };
    assert_eq!(child("plain")["target_id"], "F/PLAIN-0001");
    assert_eq!(child("Counter.bump")["target_id"], "");
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("breakdown:")
    );
}

#[test]
fn wire_merged_joins_sibling_calls_of_one_function() {
    let run = |merged: bool| {
        let mut rest = vec!["--entry", "twice", "--wire"];
        if merged {
            rest.push("--merged");
        }
        let out = calls(&fixture("resolve"), "src/main.ts", &rest);
        assert!(out.status.success());
        let wire: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        wire["children"].as_array().unwrap().clone()
    };
    assert_eq!(run(false).len(), 2);
    let merged = run(true);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0]["call_count"], 1);
}

#[test]
fn wire_and_graph_cannot_both_be_asked() {
    let out = calls(
        &fixture("resolve"),
        "src/main.ts",
        &["--entry", "callers", "--wire", "--graph"],
    );
    assert_eq!(out.status.code(), Some(2));
}

fn write_wrapped(dir: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("ts-cli-{dir}-{}.ts", std::process::id()));
    std::fs::write(
        &path,
        "import { wrap } from \"./lib\";\ndeclare function run(): void;\nconst a = wrap(() => {\n  run();\n  function inner() {}\n});\nconst api = { load: () => { function h() {} } };\nfunction plain() {}\n",
    )
    .unwrap();
    path
}

#[test]
fn outline_shows_wrappers_and_the_former_views_show_the_old_rule() {
    let file = write_wrapped("views");
    let path = file.to_str().unwrap();
    let text = |args: &[&str]| {
        let out = cli(args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };
    // a wrapped def ends its line with its wrapper, and what is inside it is named under it
    let current = text(&["outline", path]);
    assert_eq!(
        current,
        "Function run  2:1-2:30\n\
         Function a  3:1-6:4  wrappers: wrap\n  Function a.<locals>.inner  5:3-5:22\n\
         Method api.load  7:15-7:46\n  Function api.load.<locals>.h  7:29-7:44\n\
         Function plain  8:1-8:20\n"
    );
    // the old rule: no wrapped def, the old names and parents, the same format
    let former = text(&["outline", path, "--former"]);
    assert!(!former.contains("wrappers"), "{former}");
    assert!(former.contains("\nFunction inner  5:3-5:22\n"), "{former}");
    assert!(former.contains("\nFunction api.h  7:29-7:44\n"), "{former}");
    assert!(!former.contains("Function a "), "{former}");
    // the renames: each old def the old rule named otherwise, in source order
    assert_eq!(
        text(&["outline", path, "--renames"]),
        "inner -> a.<locals>.inner\napi.h -> api.load.<locals>.h\n"
    );
    assert_eq!(
        cli(&["outline", path, "--former", "--renames"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(cli(&["files", "d", "f", "--former"]).status.code(), Some(2));
    std::fs::remove_file(file).unwrap();
}
