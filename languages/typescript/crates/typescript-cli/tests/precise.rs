//! `typescript-cli calls … --precise`: the context layer on (the default since TC5 step 8, D64). On these scenarios the layer changes no edge, so the
//! tree, the wire, the merged wire and stderr are byte for byte what the run with `--engine-only` prints.
//!
//! The layer does count what it read, in `stats.language` (for example `key_slot_objects_two_or_more`). So `--graph` is the same text
//! once the `language: { … }` block of `stats` is taken out of both, and the precise block must hold every entry of the `--engine-only`
//! one with the same number: the layer adds counters of its own, it never changes or drops one the default resolver says.

use std::path::PathBuf;
use std::process::{Command, Output};

fn scenario(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../scenarios")
        .join(name)
        .join("typescript")
}

/// `typescript-cli calls <scenario>/typescript main.ts --entry main <flags>`.
fn calls(scenario_name: &str, flags: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_typescript-cli"))
        .arg("calls")
        .arg(scenario(scenario_name))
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

/// The text with the number of `summaries reused` (`reuse_hits` in the graph print, and `value_walks`) masked. The count of reuses is a cost, not an answer: a value walk
/// (the layer on) moves a walk into a reuse, so it differs between `--engine-only` and `--precise`. The tree, the edges and every
/// other line must stay equal.
fn mask_reuse(text: &str) -> String {
    text.lines()
        .map(|line| {
            if line.contains("summaries reused")
                || line.contains("reuse_hits")
                || line.contains("value_walks")
            {
                line.chars()
                    .map(|c| if c.is_ascii_digit() { '#' } else { c })
                    .collect()
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<String>>()
        .join("\n")
}

/// Splits the `Debug` text of a graph at the `language: { … }` block of `stats`: the text with the block cut out, and the
/// block's entries as `(name, number)` lines. An empty block prints as `language: {},` on one line; a full one prints one
/// `"name": n,` line per entry between `language: {` and `},`. Any other shape is a failure of this test, not a guess.
fn split_language(text: &str) -> (String, Vec<String>) {
    let lines: Vec<&str> = text.lines().collect();
    let starts: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i].trim_start().starts_with("language: {"))
        .collect();
    assert_eq!(starts.len(), 1, "expected one `language: {{` line");
    let start = starts[0];
    let first = lines[start].trim();
    let (end, entries) = if first == "language: {}," {
        (start, Vec::new())
    } else {
        assert_eq!(first, "language: {", "unknown shape of the language block");
        let close = (start + 1..lines.len())
            .find(|&i| lines[i].trim() == "},")
            .expect("the language block has no closing `},`");
        let entries = lines[start + 1..close]
            .iter()
            .map(|l| l.trim().to_string())
            .collect();
        (close, entries)
    };
    let mut rest = lines[..start].to_vec();
    rest.extend_from_slice(&lines[end + 1..]);
    (rest.join("\n"), entries)
}

/// Every entry of `plain` is in `precise`, with the same number.
fn assert_keeps_entries(plain: &[String], precise: &[String], at: &str) {
    for entry in plain {
        assert!(
            precise.contains(entry),
            "language entry {entry} of the plain run is missing or changed with --precise: {at}\nprecise has {precise:?}"
        );
    }
}

/// The run with `--precise` against the run with `--engine-only` (the plain run), on the scenarios where the layer changes no edge.
#[test]
fn precise_prints_what_engine_only_prints() {
    let scenarios = [
        "construct-marked-class",
        "external-call",
        "recursion-direct",
        "straight-line",
        // `method-on-class`: from TC5 step 4a `Counter.bump` reads `this`, so its key holds the receiver's class (a digest; the same edges)
        // `two-callers` is the scenario TC5 changes (an instance's own `write` is drawn inside `emit`), so the layer does not print what `--engine-only` prints there
    ];
    let outputs: [&[&str]; 4] = [&[], &["--wire"], &["--wire", "--merged"], &["--graph"]];
    for name in scenarios {
        for flags in outputs {
            let mut engine_only = flags.to_vec();
            engine_only.push("--engine-only");
            let plain = calls(name, &engine_only);
            let mut with = flags.to_vec();
            with.push("--precise");
            let precise = calls(name, &with);
            let at = format!("{name} {flags:?}");
            if flags == ["--graph"] {
                let (plain_rest, plain_language) = split_language(&stdout(&plain));
                let (precise_rest, precise_language) = split_language(&stdout(&precise));
                assert_eq!(
                    mask_reuse(&plain_rest),
                    mask_reuse(&precise_rest),
                    "stdout outside language: {at}"
                );
                assert_keeps_entries(&plain_language, &precise_language, &at);
            } else {
                assert_eq!(
                    mask_reuse(&stdout(&plain)),
                    mask_reuse(&stdout(&precise)),
                    "stdout: {at}"
                );
            }
            assert_eq!(
                mask_reuse(&stderr(&plain)),
                mask_reuse(&stderr(&precise)),
                "stderr: {at}"
            );
        }
    }
}

#[test]
fn the_usage_names_precise() {
    let out = Command::new(env!("CARGO_BIN_EXE_typescript-cli"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("--precise"), "{}", stderr(&out));
}

/// The default is the layer (D64): no flag prints what `--precise` prints, and `--engine-only` prints something else. `two-callers` is the scenario where
/// the layer draws an instance's own `write` inside `emit`, so the two precisions give different graphs there.
#[test]
fn with_no_flag_the_layer_is_on_and_engine_only_turns_it_off() {
    let none = stdout(&calls("two-callers", &["--graph"]));
    let precise = stdout(&calls("two-callers", &["--graph", "--precise"]));
    let engine_only = stdout(&calls("two-callers", &["--graph", "--engine-only"]));
    assert_eq!(none, precise, "no flag is --precise");
    assert_ne!(
        none, engine_only,
        "--engine-only is the engine's resolver alone"
    );
}
