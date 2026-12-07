//! `Entry::File` (D32, M step 2): the file's own code is a def of its own, the module. Each fixture is one pattern of the 461 call sites that no tree drew
//! (`docs/03-typescript/09-module-def.md` §1). **The expected trees were written by hand before the first run.**

mod common;

use std::path::{Path, PathBuf};

use analyzer_testkit::graph::check_invariants;
use common::{call_graph, edges_as_text};
use typescript_analysis::{
    Budget, Cancel, DefKind, Entry, Graph, Project, RenderOptions, Session, StableDef, WireOptions,
    WireStyle, breakdown, render, to_text, wire,
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-entry")
}

fn project() -> Project {
    Project::open(&root(), Path::new("src/store.ts")).unwrap()
}

fn file_graph(file: &str) -> Option<Graph> {
    call_graph(
        &project(),
        file,
        &Entry::File,
        &common::engine_options(),
        &Cancel::new(),
    )
}

fn tree_of(file: &str) -> String {
    let graph = file_graph(file).unwrap_or_else(|| panic!("no file entry for {file}"));
    check_invariants(&graph);
    to_text(&render(
        &graph,
        &graph.entries[0],
        &RenderOptions::default(),
    ))
}

#[test]
fn a_store_draws_the_calls_of_its_anonymous_actions_under_the_module() {
    // `useStore` is a wrapped def (W1) and `inc` an arrow of the literal its arrow gives back (W1c, D87 (2)): `inc` is a def, `[Passed]` in `useStore`, and `log`
    // is drawn under it; `set` is a parameter, unresolved, not drawn.
    assert_eq!(
        tree_of("src/store.ts"),
        "src/store.ts\n  useStore [Passed]\n    useStore.<locals>.inc [Passed]\n      log\n  create\n"
    );
}

#[test]
fn a_forward_ref_component_is_drawn_under_the_module() {
    assert_eq!(
        tree_of("src/button.ts"),
        "src/button.ts\n  Button [Passed]\n    label\n  forwardRef\n"
    );
}

#[test]
fn a_test_files_callbacks_are_drawn_under_the_module() {
    assert_eq!(
        tree_of("src/spec.test.ts"),
        "src/spec.test.ts\n  describe\n  it\n  f\n"
    );
}

#[test]
fn a_schema_callback_is_drawn_under_the_module() {
    // `schema.object` is a def (an arrow-or-method of a `const` literal), it constructs a `Schema`; `refine` is a method; `check` is in `S`, a wrapped def
    // whose wrapper text is `schema.object.refine`
    assert_eq!(
        tree_of("src/schema.ts"),
        "src/schema.ts\n  S [Passed]\n    check\n  schema.object\n    Schema\n  Schema.refine\n"
    );
}

/// A wrapped def at the top of a file (W1, D76): the module hands it over where it is written (row `wrapped`), so it is drawn `[Passed]` under the file's own
/// code with its calls under it. `caller`'s `record("x")` is a call of the library-made function and not an edge to it (row `wrapped-call`).
#[test]
fn a_wrapped_def_at_the_top_of_a_file_is_drawn_under_the_module() {
    let wrapped = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/wrapped");
    let project = Project::open(&wrapped, Path::new("src/call.ts")).unwrap();
    let graph = call_graph(
        &project,
        "src/call.ts",
        &Entry::File,
        &common::engine_options(),
        &Cancel::new(),
    )
    .expect("a file entry for src/call.ts");
    check_invariants(&graph);
    assert_eq!(
        to_text(&render(
            &graph,
            &graph.entries[0],
            &RenderOptions::default()
        )),
        "src/call.ts\n  record [Passed]\n    send\n"
    );
}

#[test]
fn a_property_assigned_function_is_drawn_under_the_module() {
    assert_eq!(tree_of("src/assigned.ts"), "src/assigned.ts\n  g\n");
}

#[test]
fn an_iife_is_drawn_under_the_module() {
    assert_eq!(tree_of("src/iife.ts"), "src/iife.ts\n  h\n");
}

/// H10: the call of a function expression written in place is `Unresolved`, and counted, as it always was; only the reason is new. It was `no_declaration`,
/// which says the engine could not tell, and nothing about an IIFE is unknown.
#[test]
fn an_iifes_own_call_has_its_own_reason() {
    let graph = file_graph("src/iife.ts").unwrap();
    let summary = breakdown(&graph);
    assert_eq!(summary.unresolved, 1);
    assert_eq!(
        summary.reasons.into_iter().collect::<Vec<_>>(),
        [("anonymous_function_called".to_owned(), 1)]
    );
    // the edge counts are what they were: `h` is a call, the IIFE itself one unresolved edge
    assert_eq!(summary.calls, 1);
}

#[test]
fn an_anonymous_iife_is_unresolved_and_a_named_one_is_a_call_to_its_def() {
    let graph = file_graph("src/iife-forms.ts").unwrap();
    check_invariants(&graph);
    let summary = breakdown(&graph);
    // the arrow, the function, the async arrow and `!(function(){})()`: four calls of a function with no name to enter, and their calls are the module's
    assert_eq!(
        summary.reasons.into_iter().collect::<Vec<_>>(),
        [("anonymous_function_called".to_owned(), 4)]
    );
    assert_eq!(summary.unresolved, 4);
    // the named ones (H11): the tree shows each with `h` under it, in source order, after the four anonymous bodies' `h`
    assert_eq!(
        tree_of("src/iife-forms.ts"),
        "src/iife-forms.ts
  h
  h
  h
  h
  named
    h
  n2
    h
  n3
    h
  n5
    h
"
    );
    // exactly one edge at each callee, a Call; the hand-over rule (D22) adds no Passed edge for the same name
    let edges = edges_as_text(&graph, &root());
    for name in ["named", "n2", "n3", "n5"] {
        let to_it: Vec<&String> = edges
            .iter()
            .filter(|edge| {
                edge.starts_with("src/iife-forms.ts |") && edge.ends_with(&format!("| call {name}"))
            })
            .collect();
        assert_eq!(to_it.len(), 1, "{name}: {edges:#?}");
    }
    assert!(
        !edges.iter().any(|edge| edge.contains("| pass ")),
        "{edges:#?}"
    );
    // the module has one edge for each of the 4 anonymous bodies' `h`, and none for the named bodies' (they are the named defs')
    assert_eq!(
        edges
            .iter()
            .filter(|edge| edge.starts_with("src/iife-forms.ts |") && edge.ends_with("| call h"))
            .count(),
        4
    );
}

#[test]
fn a_named_iife_in_a_function_is_a_call_to_its_def() {
    let project = project();
    let entry = Entry::Def {
        qualname: "inside",
        occurrence: 0,
    };
    let graph = call_graph(
        &project,
        "src/iife-forms.ts",
        &entry,
        &common::engine_options(),
        &Cancel::new(),
    )
    .unwrap();
    check_invariants(&graph);
    assert_eq!(
        to_text(&render(
            &graph,
            &graph.entries[0],
            &RenderOptions::default()
        )),
        "inside\n  inside.<locals>.n1\n    h\n"
    );
    assert_eq!(breakdown(&graph).unresolved, 0);
}

#[test]
fn a_file_with_no_top_level_code_is_the_root_alone() {
    assert_eq!(tree_of("src/empty.ts"), "src/empty.ts\n");
    let graph = file_graph("src/empty.ts").unwrap();
    assert!(graph.edges.is_empty());
}

#[test]
fn the_root_row_is_the_files_own() {
    let graph = file_graph("src/store.ts").unwrap();
    let row = graph
        .defs
        .iter()
        .find(|def| def.kind == DefKind::Module)
        .expect("the module's row");
    assert_eq!(row.qname, "src/store.ts");
    assert_eq!(row.qualname, "");
    assert_eq!(row.occurrence, 0);
    assert_eq!(row.file, "src/store.ts");
    let text = std::fs::read_to_string(root().join("src/store.ts")).unwrap();
    assert_eq!(
        (row.range.start, row.range.end),
        (0, u32::try_from(text.len()).unwrap())
    );
    assert_eq!(
        row.id,
        StableDef::Path {
            module: "src/store.ts".into(),
            qname: String::new(),
            nth: 0
        }
    );
}

#[test]
fn the_wire_root_is_a_module_with_no_name_and_no_id() {
    let graph = file_graph("src/store.ts").unwrap();
    let style = WireStyle {
        function_prefix: "F/".into(),
        class_prefix: "C/".into(),
    };
    let frame = wire(
        &graph,
        &graph.entries[0],
        &project(),
        &WireOptions::new(style, true, RenderOptions::default()),
    );
    assert_eq!(frame.target_kind, Some(DefKind::Module));
    assert_eq!(frame.target_qualname, "");
    assert_eq!(frame.target_id, "");
    assert_eq!(frame.target_file.as_deref(), Some("src/store.ts"));
    let names: Vec<&str> = frame
        .children
        .iter()
        .map(|child| child.target_qualname.as_str())
        .collect();
    assert_eq!(names, ["useStore", "create"]);
}

#[test]
fn the_edges_of_the_module_are_read_at_the_files_own_offsets() {
    let graph = file_graph("src/store.ts").unwrap();
    assert_eq!(
        edges_as_text(&graph, &root()),
        [
            "src/store.ts | useStore | pass useStore",
            "src/store.ts | create | call create",
            "create | init | unresolved function_typed_value",
            "useStore | inc | pass useStore.<locals>.inc",
            "useStore.<locals>.inc | set | unresolved function_typed_value",
            "useStore.<locals>.inc | log | call log",
        ]
    );
}

#[test]
fn a_function_entry_is_what_it_was() {
    let entry = Entry::Def {
        qualname: "mid",
        occurrence: 0,
    };
    let graph = call_graph(
        &project(),
        "src/cut.ts",
        &entry,
        &common::engine_options(),
        &Cancel::new(),
    )
    .unwrap();
    assert_eq!(
        to_text(&render(
            &graph,
            &graph.entries[0],
            &RenderOptions::default()
        )),
        "mid\n  leaf\n"
    );
}

#[test]
fn a_session_gives_the_module_a_budget_and_a_cut_def_continues_from_there() {
    let session =
        Session::open(&root(), Path::new("src/cut.ts"), common::engine_options()).unwrap();
    let first = session
        .graph(
            "src/cut.ts",
            &Entry::File,
            &Budget::new(Some(1), None),
            &Cancel::new(),
        )
        .unwrap();
    check_invariants(&first);
    common::assert_no_outline_gap(&first);
    assert_eq!(first.stats.frontier, 1);
    let drawn = to_text(&render(
        &first,
        &first.entries[0],
        &RenderOptions::default(),
    ));
    assert!(drawn.starts_with("src/cut.ts\n  mid"), "{drawn}");
    // `mid` asked for as a new entry continues from there
    let continued = session
        .graph(
            "src/cut.ts",
            &Entry::Def {
                qualname: "mid",
                occurrence: 0,
            },
            &Budget::default(),
            &Cancel::new(),
        )
        .unwrap();
    assert_eq!(
        to_text(&render(
            &continued,
            &continued.entries[0],
            &RenderOptions::default()
        )),
        "mid\n  leaf\n"
    );
}

#[test]
fn a_file_outside_the_root_or_in_node_modules_has_no_file_entry() {
    let outside = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/outside-root/app");
    let app = Project::open(&outside, Path::new("src/main.ts")).unwrap();
    let none = |project: &Project, file: &str| {
        call_graph(
            project,
            file,
            &Entry::File,
            &common::engine_options(),
            &Cancel::new(),
        )
        .is_none()
    };
    assert!(none(&app, "../shared/lib.ts"));
    assert!(
        call_graph(
            &app,
            "src/main.ts",
            &Entry::File,
            &common::engine_options(),
            &Cancel::new()
        )
        .is_some()
    );
    let modules = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/node-modules-source");
    let inner = Project::open(&modules, Path::new("src/main.ts")).unwrap();
    assert!(none(&inner, "node_modules/lib/index.ts"));
    assert!(
        call_graph(
            &inner,
            "src/main.ts",
            &Entry::File,
            &common::engine_options(),
            &Cancel::new()
        )
        .is_some()
    );
    // and a file the project does not hold, or that is not code
    assert!(none(&inner, "src/nothing.ts"));
}
