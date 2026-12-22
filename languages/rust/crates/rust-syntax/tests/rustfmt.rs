//! RS2 §7: `rustfmt` leaves a planned marker alone. Every def of every fixture that takes a marker gets one; the text is formatted with
//! the repo's `rustfmt.toml`, and again with `wrap_comments = true`; each marker line must come out byte-identical (apart from the
//! indentation `rustfmt` chooses) and must still be read from the same def. A test, not a spike, because a `rustfmt` update can change the
//! answer. It needs `rustfmt` on the PATH (the toolchain of `rust-toolchain.toml` has it).

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

use analyzer_core::edit::apply;
use rust_syntax::{Edition, MarkerStyle, header_marker, outline, plan_header_marker, plan_marker};

const STYLE: MarkerStyle<'static> = MarkerStyle {
    label: "ID",
    placement: rust_syntax::Placement::Docstring,
};
const CONFIG: &str = "../../../../rustfmt.toml";

/// `text` with a marker `fmt-N` on every def that takes one, and the line each one was written as (without its indentation).
fn mark_everything(text: &str) -> (String, Vec<(String, String)>) {
    let mut text = text.to_owned();
    let mut written = Vec::new();
    loop {
        let marker_text = format!("fmt-{}", written.len());
        let defs = outline(&text, Edition::E2024, STYLE).defs;
        let Some(edit) = defs
            .iter()
            .find_map(|d| plan_marker(&text, Edition::E2024, d, &marker_text, STYLE).ok())
        else {
            // the header last, once every def has its marker
            if let Ok(edit) = plan_header_marker(&text, "fmt-header", STYLE) {
                text = apply(&text, &[edit]).unwrap();
            }
            return (text, written);
        };
        let line = edit
            .text
            .lines()
            .find(|l| l.contains(&format!("ID: {marker_text}")))
            .expect("the edit holds the marker line")
            .trim()
            .to_owned();
        text = apply(&text, &[edit]).unwrap();
        written.push((marker_text, line));
    }
}

/// Is the header of `marked` directly under a block of `//` lines in which one is wider than `rustfmt`'s `comment_width` (80)? With
/// `wrap_comments` such a block is refilled as one paragraph: a header that is part of it is joined to the text above
/// (`// end ID: fmt-header`; see `a_header_with_no_empty_line_under_a_wide_comment_is_joined_by_wrap_comments`).
fn header_is_under_a_wide_comment(marked: &str) -> bool {
    let lines: Vec<&str> = marked.lines().collect();
    let Some(at) = lines.iter().position(|l| l.trim() == "// ID: fmt-header") else {
        return false;
    };
    lines[..at]
        .iter()
        .rev()
        .map(|l| l.trim_start())
        .take_while(|l| l.starts_with("//") && !l.starts_with("///") && !l.starts_with("//!"))
        .any(|l| l.len() > 80)
}

fn rustfmt(text: &str, extra: &[&str]) -> Result<String, String> {
    let mut child = Command::new("rustfmt")
        .args(["--edition", "2024", "--config-path", CONFIG])
        .args(extra)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("rustfmt is installed");
    let mut stdin = child.stdin.take().unwrap();
    let input = text.to_owned();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap().unwrap();
    if out.status.success() {
        Ok(String::from_utf8(out.stdout).unwrap())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).into_owned())
    }
}

/// The def (qualname, occurrence) each marker of `fmt-N` is on.
///
/// `rustfmt` writes the ABI that `extern fn` leaves out (`extern "C" fn`). A type is named as it is written, so an impl with such a type
/// in its header (`type_text_spacing.rs`), and what is in it, is renamed by that rewrite: the def is the same, and only it is allowed for.
fn homes(text: &str) -> Vec<(String, String)> {
    let o = outline(text, Edition::E2024, STYLE);
    let occurrences = rust_syntax::occurrences(&o);
    let mut homes: Vec<_> = o
        .defs
        .iter()
        .zip(occurrences)
        .filter_map(|(d, n)| {
            let m = d.marker.as_ref()?;
            m.starts_with("fmt-").then(|| {
                let qualname = d.qualname.replace("extern fn", "extern \"C\" fn");
                (m.clone(), format!("{qualname}#{n}"))
            })
        })
        .collect();
    homes.sort();
    homes
}

#[test]
fn rustfmt_leaves_every_planned_marker_alone() {
    let mut checked = 0;
    let mut files = 0;
    let mut wide_headers = 0;
    for entry in fs::read_dir("tests/fixtures").unwrap() {
        let path = entry.unwrap().path();
        let text = fs::read_to_string(&path).unwrap();
        // `rustfmt` does not format a file that does not parse
        if !outline(&text, Edition::E2024, STYLE)
            .syntax_errors
            .is_empty()
        {
            continue;
        }
        let (marked, written) = mark_everything(&text);
        if written.is_empty() {
            continue;
        }
        files += 1;
        for (name, extra) in [
            ("repo config", vec![]),
            ("wrap_comments", vec!["--config", "wrap_comments=true"]),
        ] {
            let formatted = rustfmt(&marked, &extra).unwrap_or_else(|e| {
                panic!("{} with {name}: rustfmt refused:\n{e}", path.display())
            });
            for (marker_text, line) in &written {
                assert!(
                    formatted.lines().any(|l| l.trim() == line),
                    "{} with {name}: the line of {marker_text}, `{line}`, was changed",
                    path.display()
                );
            }
            // the header is read from the formatted text too, under a wide `//` run or not (RS2 §6: the empty `//` line)
            if name == "wrap_comments" && header_is_under_a_wide_comment(&marked) {
                wide_headers += 1;
            }
            if marked.contains("ID: fmt-header") {
                assert!(
                    formatted.lines().any(|l| l.trim() == "// ID: fmt-header"),
                    "{} with {name}: the header line was changed",
                    path.display()
                );
                assert_eq!(
                    header_marker(&formatted, STYLE).as_deref(),
                    Some("fmt-header"),
                    "{} with {name}: the header is no longer read",
                    path.display()
                );
            }
            assert_eq!(
                homes(&formatted),
                homes(&marked),
                "{} with {name}: a marker moved to another def",
                path.display()
            );
            checked += written.len();
        }
    }
    assert!(
        files >= 20 && checked >= 300,
        "{files} files, {checked} markers checked"
    );
    // the shape the empty `//` line is for was among them, not only a few lucky ones
    assert!(
        wide_headers >= 10,
        "{wide_headers} headers under a wide comment"
    );
}

/// The control: `wrap_comments` does change a comment, here a long summary line, so a marker that comes out unchanged was left alone by a
/// `rustfmt` that was looking at comments, not by one that was not.
#[test]
fn wrap_comments_is_in_effect_and_still_leaves_the_marker() {
    let long = format!("/// {}\nfn f() {{}}\n", "word ".repeat(40));
    let (marked, written) = mark_everything(&long);
    let plain = rustfmt(&marked, &[]).unwrap();
    let wrapped = rustfmt(&marked, &["--config", "wrap_comments=true"]).unwrap();
    assert_eq!(
        plain.lines().count(),
        marked.lines().count(),
        "the repo config leaves comments"
    );
    assert!(
        wrapped.lines().count() > plain.lines().count(),
        "the long line was re-wrapped:\n{wrapped}"
    );
    let (_, line) = &written[0];
    assert!(plain.lines().any(|l| l.trim() == line));
    assert!(wrapped.lines().any(|l| l.trim() == line));
}

/// The reason for the empty `//` line of RS2 §6, kept as a canary: a header that is the last line of a `//` block in which one line is wider
/// than `comment_width` (80) is joined to the text above by `wrap_comments`, which refills the block as one paragraph, and then reads as
/// nothing (a second plan would write another). The text is written by hand here, with no empty `//` line, because a plan never does. If
/// `rustfmt` stops doing this, the empty line is no longer needed: say so in §6.
#[test]
fn a_header_with_no_empty_line_under_a_wide_comment_is_joined_by_wrap_comments() {
    // 90 columns and a short tail, so that the refill leaves the header on the tail's line
    let wide = format!("// {}end\n", "word ".repeat(18));
    let by_hand = format!("{wide}// ID: fmt-header\nfn f() {{}}\n");
    assert!(header_is_under_a_wide_comment(&by_hand));
    assert_eq!(
        header_marker(&rustfmt(&by_hand, &[]).unwrap(), STYLE).as_deref(),
        Some("fmt-header"),
        "the repo's own config leaves it alone"
    );
    let wrapped = rustfmt(&by_hand, &["--config", "wrap_comments=true"]).unwrap();
    assert!(wrapped.contains("end ID: fmt-header"), "{wrapped}");
    assert_eq!(header_marker(&wrapped, STYLE), None);
}

/// What the plan writes instead survives: under the same wide block the plan puts an empty `//` line first, and the header comes out of
/// `wrap_comments` unchanged, still read, and a second plan still answers `AlreadyMarked`.
#[test]
fn a_planned_header_under_a_wide_comment_survives_wrap_comments() {
    let wide = format!("// {}end\nfn f() {{}}\n", "word ".repeat(18));
    let edit = plan_header_marker(&wide, "fmt-header", STYLE).unwrap();
    let marked = apply(&wide, &[edit]).unwrap();
    assert!(header_is_under_a_wide_comment(&marked));
    assert!(marked.contains("end\n//\n// ID: fmt-header\n"), "{marked}");
    let wrapped = rustfmt(&marked, &["--config", "wrap_comments=true"]).unwrap();
    assert_eq!(wrapped.matches("ID: fmt-header").count(), 1);
    assert!(
        wrapped.lines().any(|l| l == "// ID: fmt-header"),
        "{wrapped}"
    );
    assert_eq!(
        header_marker(&wrapped, STYLE).as_deref(),
        Some("fmt-header")
    );
    assert!(matches!(
        plan_header_marker(&wrapped, "other", STYLE),
        Err(rust_syntax::Skip::AlreadyMarked { .. })
    ));
}
