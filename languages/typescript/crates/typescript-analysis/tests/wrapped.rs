//! W1 (D76-D81), the proofs the policy snapshots cannot give.
//!
//! **Proof 2 (and W1c proof 3), every def this release adds is led to.** For every def of every source file of every fixture project that has no former
//! name (`former_names`: the code before W1 did not have it: a wrapped def, a member written in place, a nested holder), the body it is
//! written in (the def around it, or the file) has a passed edge to it. The coverage scan (`sem/coverage.rs`) cannot say this: it takes every def as an
//! entry, so a def that nothing leads to still has its calls drawn, and the tree from the code that owns it would silently lack it.
//!
//! A def written in a **class body** (a class property holding a wrapping call) is listed apart and asserted nowhere: nothing leads to it, as nothing
//! leads to an arrow field (D81, rows `class-body` and `wrapped-class-property`); the construction draws the initializer's own sites and the def is an entry
//! of its own.
//!
//! **The counter.** The snapshot of a row does not print `library_made_function`; the rows `wrapped-call` and `wrapped-jsx` say it is 1.

mod common;

use std::path::{Path, PathBuf};

use analyzer_testkit::graph::check_invariants;
use common::{call_graph, engine_options};
use typescript_analysis::{Cancel, DefKind, EdgeTo, Entry, Project, breakdown};
use typescript_syntax::{Dialect, former_names, outline};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Every project: a folder of `tests/fixtures` or of `tests/fixtures/context` that has a `tsconfig.json`, sorted.
fn projects() -> Vec<PathBuf> {
    let mut found = Vec::new();
    for parent in [fixtures(), fixtures().join("context")] {
        for entry in std::fs::read_dir(&parent).unwrap().flatten() {
            let dir = entry.path();
            if dir.join("tsconfig.json").is_file() {
                found.push(dir);
            }
        }
    }
    found.sort();
    found
}

/// The source files under `dir`, as paths relative to it with `/`: not a `.d.ts`, nothing under `node_modules`, sorted.
fn sources(dir: &Path, below: &str, found: &mut Vec<String>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let relative = if below.is_empty() {
            name.clone()
        } else {
            format!("{below}/{name}")
        };
        if path.is_dir() {
            if name != "node_modules" {
                sources(&path, &relative, found);
            }
        } else if !name.ends_with(".d.ts") && Dialect::from_path(&name).is_some() {
            found.push(relative);
        }
    }
}

#[test]
fn every_def_without_a_former_name_is_led_to_by_the_body_it_is_written_in() {
    let mut led_to = Vec::new();
    let mut in_a_class_body = Vec::new();
    for root in projects() {
        let label = root
            .strip_prefix(fixtures())
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let mut files = Vec::new();
        sources(&root, "", &mut files);
        for file in files {
            let text = std::fs::read_to_string(root.join(&file)).unwrap();
            let outline = outline(&text, Dialect::from_path(&file).unwrap(), common::STYLE);
            // the number of defs of the same qualname before this one in the file: the `occurrence` a request names a def by (D18)
            let occurrence = |index: usize| {
                outline.defs[..index]
                    .iter()
                    .filter(|earlier| earlier.qualname == outline.defs[index].qualname)
                    .count()
            };
            // the defs the rule before W1 had; every other def is one this release adds (D76, D87, D88)
            let former: Vec<usize> =
                former_names(&text, Dialect::from_path(&file).unwrap(), common::STYLE)
                    .iter()
                    .map(|f| f.def)
                    .collect();
            let mut project: Option<Project> = None;
            for (index, def) in outline.defs.iter().enumerate() {
                if former.contains(&index) {
                    continue;
                }
                let named = format!("{label} {file} {}", def.qualname);
                let parent = def.parent.map(|parent| &outline.defs[parent]);
                if parent.is_some_and(|parent| parent.kind == DefKind::Class) {
                    in_a_class_body.push(named);
                    continue;
                }
                let project = project.get_or_insert_with(|| {
                    Project::open(&root, Path::new(&file))
                        .unwrap_or_else(|error| panic!("{named}: {error:?}"))
                });
                let parent_index = def.parent;
                let graph = call_graph(
                    project,
                    &file,
                    &match (parent, parent_index) {
                        (Some(parent), Some(parent_index)) => Entry::Def {
                            qualname: &parent.qualname,
                            occurrence: u16::try_from(occurrence(parent_index)).unwrap(),
                        },
                        _ => Entry::File,
                    },
                    &engine_options(),
                    &Cancel::new(),
                )
                .unwrap_or_else(|| panic!("{named}: no graph for the body it is written in"));
                check_invariants(&graph);
                // matched by file, qualname and occurrence: the three words that name a def in a request (D20)
                let want = u16::try_from(occurrence(index)).unwrap();
                let target = graph
                    .defs
                    .iter()
                    .find(|d| d.file == file && d.qualname == def.qualname && d.occurrence == want)
                    .unwrap_or_else(|| panic!("{named}: the def is not in the graph of the body it is written in (nothing hands it over)"));
                let led = graph.edges.iter().any(|edge| {
                    edge.passed
                        && matches!(&edge.to, EdgeTo::Context(id, _) if id.func == target.id)
                });
                assert!(
                    led,
                    "{named}: nothing in the body it is written in hands it over"
                );
                led_to.push(named);
            }
        }
    }
    println!("led to ({}):\n{}", led_to.len(), led_to.join("\n"));
    println!(
        "in a class body ({}):\n{}",
        in_a_class_body.len(),
        in_a_class_body.join("\n")
    );
    assert_eq!(led_to.len(), LED_TO, "{led_to:#?}");
    assert_eq!(
        in_a_class_body.len(),
        IN_A_CLASS_BODY,
        "{in_a_class_body:#?}"
    );
}

const LED_TO: usize = 33;
const IN_A_CLASS_BODY: usize = 2;

/// The rows `wrapped-call` and `wrapped-jsx`: the wrapping call's own result is a library-made function, counted once, as before W1, **unless** W2 reaches the
/// def: a call of `record` is the def (`src/call.ts`, class 2), so it counts 0; `<Fwd />` stays a leaf (`forwardRef` is class 3 and has no row in the fixture),
/// so `src/fwd.tsx` still counts 1.
#[test]
fn the_library_made_function_is_counted_where_the_rows_say() {
    let root = fixtures().join("wrapped");
    for (file, entry, counted) in [("src/call.ts", "caller", 0), ("src/fwd.tsx", "Page", 1)] {
        let graph = graph_of(&root, file, entry);
        assert_eq!(breakdown(&graph).library_made, counted, "{file} {entry}");
    }
}

/// The graph of `entry` of `file` in the fixture project `root`, the layer off, with the fixture's own stubs.
fn graph_of(root: &Path, file: &str, entry: &str) -> typescript_analysis::Graph {
    let project = common::open_fixture(root, Path::new(file)).unwrap();
    call_graph(
        &project,
        file,
        &Entry::Def {
            qualname: entry,
            occurrence: 0,
        },
        &engine_options(),
        &Cancel::new(),
    )
    .unwrap()
}

/// Row `wrapped-call-chain`: the two names hold what no wrapper returned (`.bind(null)` after the wrapping call, a call of its result), so each of the two sites
/// is counted `wrapped_call_not_outermost`. `callIdentity` (`const f = id(…)`, the wrapping call is the whole value) counts none, and the key is not in the
/// stats at all (a counter is said only when above 0).
#[test]
fn a_wrapper_that_is_not_the_whole_value_is_counted() {
    let root = fixtures().join("wrapped");
    let count = |file: &str, entry: &str| {
        graph_of(&root, file, entry)
            .stats
            .language
            .get("wrapped_call_not_outermost")
            .copied()
            .unwrap_or(0)
    };
    assert_eq!(count("src/w2_chain.ts", "callChain"), 2);
    assert_eq!(count("src/w2_identity.ts", "callIdentity"), 0);
}
