//! `call_graph` through the public API (RS4 §8, §9 step 4): the first trees of the policy workspace, the invariants and determinism of its graphs, the
//! entries that are `None`, and what a load that could not do as asked says in the graph's `Stats.language`.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock};

use analyzer_testkit::graph::{assert_deterministic, check_invariants};
use rust_analysis::{
    Cancel, DefKind, EdgeTo, Entry, Graph, LoadOptions, MarkerStyle, Options, Project,
    RenderOptions, Root, StableDef, breakdown, call_graph, render, to_text,
};

mod common;
use common::{
    POLICY_ENTRIES as ENTRIES, copy_of_fixture, frozen_open_counts, one_load, open_counts_of,
    shared,
};

fn options() -> Options {
    Options::new(MarkerStyle::docstring("ID"))
}

fn open(root: &Path, file: &str) -> Project {
    Project::open(root, Path::new(file), &LoadOptions::default()).expect("the fixture loads")
}

fn graph(project: &Project, file: &str, qualname: &str, occurrence: u16) -> Option<Graph> {
    call_graph(
        project,
        file,
        &Entry::Def {
            qualname,
            occurrence,
        },
        &options(),
        &Cancel::new(),
    )
}

/// The policy workspace, loaded once for this test program and used by one test at a time (`common::one_load` says why). No test writes to it.
fn policy() -> MutexGuard<'static, Project> {
    static POLICY: OnceLock<Mutex<Project>> = OnceLock::new();
    shared(&POLICY, || {
        open(&copy_of_fixture("policy", "calls_shared"), "src/lib.rs")
    })
}

fn text(graph: &Graph) -> String {
    to_text(&render(graph, &graph.entries[0], &RenderOptions::default()))
}

/// The first trees, each with its breakdown, as one reviewed snapshot. The invariants hold for every graph, and the same request gives the same graph.
#[test]
fn the_first_trees_of_the_policy_workspace() {
    let project = policy();
    let mut out = String::new();
    for (file, qualname, occurrence) in ENTRIES {
        let graph = graph(&project, file, qualname, occurrence)
            .unwrap_or_else(|| panic!("{file}:{qualname} is an entry"));
        check_invariants(&graph);
        out.push_str(&format!("=== {file} {qualname}\n{}\n", text(&graph)));
        out.push_str(&breakdown(&graph).to_string());
        out.push('\n');
    }
    let snapshot = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots/trees/policy.txt");
    analyzer_testkit::expect_file(&snapshot, &out);
}

/// D44 changes what a required trait method is, not how open it is: every entry has the `open_*` counts it had before (`frozen_open_counts`).
#[test]
fn every_open_count_of_the_policy_workspace_is_what_it_was_before_d44() {
    let project = policy();
    let frozen = frozen_open_counts("policy");
    assert_eq!(frozen.len(), ENTRIES.len());
    for ((file, qualname, occurrence), (entry, counts)) in ENTRIES.into_iter().zip(frozen) {
        assert_eq!(entry, format!("{file} {qualname}"));
        let graph = graph(&project, file, qualname, occurrence).unwrap();
        assert_eq!(open_counts_of(&breakdown(&graph).open), counts, "{entry}");
    }
}

#[test]
fn the_same_request_gives_the_same_graph() {
    let project = policy();
    for (file, qualname, occurrence) in [
        ("src/calls.rs", "closures", 0),
        ("src/dispatch.rs", "impl_return_of_a_parameter", 0),
        ("src/external.rs", "std_calls", 0),
    ] {
        assert_deterministic(|| graph(&project, file, qualname, occurrence).unwrap());
    }
}

/// What is not an entry is `None`, and so is everything the plan says: a file the load does not hold, a kind that cannot start a graph, code a `cfg`
/// turns off, an occurrence that is not there, and `Entry::File` (nothing runs at the top of a Rust file).
#[test]
fn what_is_not_an_entry_is_none() {
    let project = policy();
    let none = |file: &str, qualname: &str, occurrence: u16| {
        assert!(
            graph(&project, file, qualname, occurrence).is_none(),
            "{file}:{qualname}:{occurrence}"
        );
    };
    none("src/stray.rs", "stray", 0);
    none("src/missing.rs", "plain", 0);
    none("src/lib.rs", "Writer", 0);
    none("src/lib.rs", "tests", 0);
    none("src/lib.rs", "make_fn!", 0);
    none("src/shapes.rs", "Alias", 0);
    none("src/lib.rs", "disabled", 0);
    none("src/lib.rs", "plain", 1);
    assert!(
        call_graph(
            &project,
            "src/lib.rs",
            &Entry::File,
            &options(),
            &Cancel::new()
        )
        .is_none()
    );
    // and one that is: the first of two `Rec::get`, the second, and a def written inside a body
    assert!(graph(&project, "src/shapes.rs", "Rec::get", 1).is_some());
    assert!(graph(&project, "src/calls.rs", "nested_items::{fn}::inner", 0).is_some());
}

/// A union is built like a struct (D45): the edge is a `Construct` of the union's def, with nothing to enter, and the def is a `Union`.
#[test]
fn a_union_built_is_a_construct_of_its_def() {
    let project = policy();
    let graph = graph(&project, "src/foreign_union.rs", "builds_union", 0).unwrap();
    let bits = StableDef::Path {
        module: "src/shapes.rs".to_owned(),
        qname: "Bits".to_owned(),
        nth: 0,
    };
    let [edge] = graph.edges.as_slice() else {
        panic!("{:?}", graph.edges);
    };
    assert!(
        matches!(&edge.to, EdgeTo::Construct { class, init: None, .. } if *class == bits),
        "{:?}",
        edge.to
    );
    let found = project
        .defs_named("src/shapes.rs", "Bits", MarkerStyle::docstring("ID"))
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, DefKind::Union);
}

/// `defs_named`: a qualname is not unique (D15), and the list is what a tool shows. `None` for a file the load does not hold.
#[test]
fn defs_named_lists_the_matches_and_picks_none() {
    let project = policy();
    let style = MarkerStyle::docstring("ID");
    let found = project
        .defs_named("src/shapes.rs", "Rec::get", style)
        .unwrap();
    assert_eq!(
        found
            .iter()
            .map(|d| (d.occurrence, d.kind.clone()))
            .collect::<Vec<_>>(),
        [(0, DefKind::Method), (1, DefKind::Method)]
    );
    assert!(found[0].range.start < found[1].range.start);
    // a marker is reported; a def with none says so
    let marked = project.defs_named("src/lib.rs", "marked", style).unwrap();
    assert_eq!(marked[0].marker.as_deref(), Some("marked-one"));
    assert_eq!(
        project.defs_named("src/lib.rs", "plain", style).unwrap()[0].marker,
        None
    );
    // no def of that name is an empty list, a file the load does not hold is `None`
    assert_eq!(
        project.defs_named("src/lib.rs", "nope", style),
        Some(vec![])
    );
    assert_eq!(project.defs_named("src/stray.rs", "stray", style), None);
}

/// D34: two defs of one file can carry one marker, and the first in source order owns it. `defs_named` says which, so a tool can tell a
/// person that the marker is here and another def owns it.
#[test]
fn defs_named_says_which_def_owns_its_marker() {
    let project = policy();
    let only = |qualname: &str| {
        let mut found = project
            .defs_named("src/lib.rs", qualname, MarkerStyle::docstring("ID"))
            .unwrap();
        assert_eq!(found.len(), 1, "{qualname}");
        let found = found.remove(0);
        (found.marker, found.owns_marker)
    };
    let twin = Some("twin".to_owned());
    assert_eq!(only("twin_a"), (twin.clone(), true));
    assert_eq!(only("twin_b"), (twin, false));
    // no marker, nothing to own
    assert_eq!(only("plain"), (None, false));
}

/// D74: an `impl` block is a def, so `defs_named` offers it, and it is no entry: nothing calls it and it has no body of its own.
#[test]
fn an_impl_asked_as_an_entry_is_none() {
    let project = policy();
    let found = project
        .defs_named("src/shapes.rs", "impl Rec", MarkerStyle::docstring("ID"))
        .unwrap();
    let kind = DefKind::Other("impl".to_owned());
    assert_eq!(
        found
            .iter()
            .map(|d| (d.occurrence, d.kind.clone()))
            .collect::<Vec<_>>(),
        [(0, kind.clone()), (1, kind)]
    );
    for occurrence in [0, 1] {
        assert!(graph(&project, "src/shapes.rs", "impl Rec", occurrence).is_none());
    }
}

/// The load's warnings and what it skipped are in the graph's `Stats.language`, as counts, and the breakdown says them first.
#[test]
fn a_graph_of_a_warned_load_carries_its_warning() {
    let _load = one_load();
    // cargo refuses the manifest, our reader reads it: no `std`, no dependencies, and the layout the reader could not follow is counted
    let copy = copy_of_fixture("cargo_fails", "calls_cargo_fails");
    let project = open(&copy, "src/lib.rs");
    let graph = graph(&project, "src/lib.rs", "go", 0).unwrap();
    check_invariants(&graph);
    assert_eq!(graph.stats.language["warning_cargo_failed"], 1);
    assert_eq!(graph.stats.language["layout_skipped"], 1);
    let summary = breakdown(&graph);
    assert_eq!(summary.warnings, ["cargo_failed"]);
    assert_eq!(summary.skipped["layout_skipped"], 1);
    let shown = summary.to_string();
    let first = shown.lines().nth(1).unwrap();
    assert_eq!(first, "  warnings: cargo_failed", "{shown}");
    // the project's own calls still resolve without `std`
    assert_eq!(summary.calls, 2, "{shown}");

    // a file with no manifest: rung 4
    let lone = copy_of_fixture("lone", "calls_lone");
    let project = open(&lone, "main.rs");
    let graph = graph_of(&project, "main.rs", "run");
    assert_eq!(graph.stats.language["warning_no_manifest"], 1);
    assert_eq!(breakdown(&graph).calls, 1);

    // a load that did not run the proc macro: its derive's method is not there, which is counted, and the switches left off are counted too
    let derive = copy_of_fixture("derive", "calls_derive");
    let project = Project::open(
        &derive,
        Path::new("app/src/lib.rs"),
        &LoadOptions::default(),
    )
    .unwrap();
    let graph = graph_of(&project, "app/src/lib.rs", "use_it");
    assert_eq!(graph.stats.language["unknown_method"], 1);
    assert_eq!(graph.stats.language["build_scripts_skipped"], 1);
    assert_eq!(graph.stats.language["proc_macros_skipped"], 1);
    let shown = breakdown(&graph).to_string();
    assert!(
        shown.contains("skipped on purpose: build_scripts_skipped 1, proc_macros_skipped 1"),
        "{shown}"
    );
}

/// The bridge's three ways a def of a local crate is still external (RS4 §5) are counted in the graph: a crate beside the root (`outside_root`, one per
/// call), and a def a macro made (`macro_generated_target`). The tree names them and does not enter them.
#[test]
fn a_call_into_a_local_crate_that_is_not_entered_is_counted() {
    let _load = one_load();
    let copy = copy_of_fixture("owner", "calls_owner");
    // the root is the package `app`: `member` (a workspace member) and `inside` (a path dependency) are local crates whose files are not under it
    let project = open(&copy.join("ws/app"), "src/lib.rs");
    let graph = graph_of(&project, "src/lib.rs", "run");
    check_invariants(&graph);
    assert_eq!(graph.stats.language["outside_root"], 2);
    assert_eq!(graph.stats.language["macro_generated_target"], 1);
    let shown = breakdown(&graph).to_string();
    assert!(
        shown.contains("calls into source outside the root, not walked: 2"),
        "{shown}"
    );
    assert!(
        shown.contains("calls to a def a macro or a derive made, not entered: 1"),
        "{shown}"
    );

    // with the root over the whole fixture the same two calls are project code, and are walked
    let project = open(&copy, "ws/app/src/lib.rs");
    let graph = graph_of(&project, "ws/app/src/lib.rs", "run");
    assert!(!graph.stats.language.contains_key("outside_root"));
    assert_eq!(graph.stats.language["macro_generated_target"], 1);
}

/// A struct, a union or an enum is an entry (RS4 §1): a construction with nothing to enter. The root is `Root::Construct` with no `init`, its row is the type
/// (named by its marker when it has one), and there is no context and no edge: the same node a construction is as a callee.
#[test]
fn a_struct_as_an_entry_is_a_construction_shown_by_name() {
    let project = policy();
    let file = "src/constructions.rs";
    for (qualname, kind, id) in [
        (
            "MarkedStruct",
            DefKind::Struct,
            StableDef::Marked("marked-struct".to_owned()),
        ),
        (
            "Tuple",
            DefKind::Struct,
            StableDef::Path {
                module: file.to_owned(),
                qname: "Tuple".to_owned(),
                nth: 0,
            },
        ),
        (
            "Shape",
            DefKind::Enum,
            StableDef::Path {
                module: file.to_owned(),
                qname: "Shape".to_owned(),
                nth: 0,
            },
        ),
    ] {
        let graph = graph_of(&project, file, qualname);
        check_invariants(&graph);
        let [Root::Construct { class, init: None }] = graph.entries.as_slice() else {
            panic!("{qualname}: {:?}", graph.entries);
        };
        assert_eq!(*class, id, "{qualname}");
        let [row] = graph.defs.as_slice() else {
            panic!("{qualname}: {:?}", graph.defs);
        };
        assert_eq!((row.qualname.as_str(), &row.kind), (qualname, &kind));
        assert_eq!(row.file, file);
        assert!(graph.edges.is_empty() && graph.contexts.is_empty());
        assert_eq!(text(&graph), format!("{qualname}\n"));
    }
}

/// A variant is built as its enum when it is the project's, and keeps its name when it is not: `Some`, `Ok` and `Err` are three targets, not one
/// `Option` and one `Result` (the merged wire counts a repeated name as one target).
#[test]
fn a_variant_is_its_enum_when_it_is_ours_and_named_when_it_is_not() {
    let project = policy();
    let file = "src/constructions.rs";
    let graph = graph_of(&project, file, "build_variants");
    let built: Vec<_> = graph
        .edges
        .iter()
        .filter_map(|edge| match &edge.to {
            EdgeTo::Construct { class, .. } => Some(class.clone()),
            _ => None,
        })
        .collect();
    let shape = StableDef::Path {
        module: file.to_owned(),
        qname: "Shape".to_owned(),
        nth: 0,
    };
    // `Shape::Pair(..)` and `Shape::Named { .. }`: the enum twice; `Shape::Unit` as a value is no site
    assert_eq!(built, [shape.clone(), shape]);

    let graph = graph_of(&project, file, "build_external");
    let mut names: Vec<String> = graph
        .edges
        .iter()
        .filter_map(|edge| match &edge.to {
            EdgeTo::External(external, _) => {
                Some(format!("{} {}", external.package, external.name))
            }
            _ => None,
        })
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "core ops::range::Range",
            "core option::Option::Some",
            "core result::Result::Err",
            "core result::Result::Ok",
        ]
    );
}

/// A construction is not "a body that was there and was not walked" (rule 8): a struct has no body and Rust has no constructor function. So a struct a
/// macro made is external and named, and `macro_generated_target` counts only the **calls** to what a macro made.
#[test]
fn constructing_what_a_macro_made_is_not_a_body_left_unwalked() {
    let project = policy();
    let built = graph_of(&project, "src/constructions.rs", "build_generated");
    assert_eq!(breakdown(&built).externals, 1);
    assert!(!built.stats.language.contains_key("macro_generated_target"));
    // a call to a function a macro made is one
    let called = graph_of(&project, "src/lib.rs", "calls_generated");
    assert_eq!(called.stats.language["macro_generated_target"], 1);
}

/// D22 through the graph: a def of the project that is handed over has an edge marked passed, at the hand-over, and its calls are in the tree; the rest of
/// what is handed over has no edge and is counted. A def both called and passed has both edges, at their own sites.
#[test]
fn what_is_handed_over_is_a_passed_edge_or_a_count() {
    let project = policy();
    let file = "src/passed.rs";
    let edges = |graph: &Graph| -> Vec<(u32, bool)> {
        graph
            .edges
            .iter()
            .map(|edge| (edge.site.start, edge.passed))
            .collect()
    };

    // called and handed over: two edges to `worker`, one a call and one passed, and `spawn`'s own call through its parameter
    let graph = graph_of(&project, file, "called_and_passed");
    check_invariants(&graph);
    let to_worker: Vec<bool> = graph
        .edges
        .iter()
        .filter(|edge| {
            matches!(&edge.to, EdgeTo::Context(id, _)
                if graph.defs.iter().any(|d| d.id == id.func && d.qualname == "worker"))
        })
        .map(|edge| edge.passed)
        .collect();
    assert_eq!(to_worker.iter().filter(|passed| **passed).count(), 1);
    assert_eq!(to_worker.len(), 2);
    assert_eq!(breakdown(&graph).passed, 1);
    let shown = text(&graph);
    assert!(shown.contains("worker [Passed]"), "{shown}");
    assert!(shown.contains("\n  worker\n"), "{shown}");

    // named, and by a method path: a passed edge each, walked
    for qualname in ["named", "Parser::run"] {
        let graph = graph_of(&project, file, qualname);
        assert!(graph.edges.iter().any(|edge| edge.passed), "{qualname}");
    }

    // constructors: no edge, counted; a unit struct and a unit variant are no site at all (three: `Some`, `E::P`, `Wrapper`)
    let graph = graph_of(&project, file, "constructors");
    assert_eq!(graph.stats.language["constructor_passed"], 3);
    assert!(edges(&graph).iter().all(|(_, passed)| !passed));
    assert_eq!(breakdown(&graph).constructs, 0);
    // `Self` handed over, in `impl Wrapper`
    assert_eq!(
        graph_of(&project, file, "Wrapper::all").stats.language["constructor_passed"],
        1
    );

    // a function outside project code: no edge, counted, and not an `external` edge either
    let graph = graph_of(&project, file, "externals");
    assert_eq!(graph.stats.language["external_passed"], 1);
    let summary = breakdown(&graph);
    assert_eq!(summary.passed, 0);
    assert_eq!(summary.external_passed, 1);
    assert!(
        summary
            .to_string()
            .contains("handed over and not called (no edge)")
    );

    // whatever the cause: a function a project macro made is counted the same, and is not also a `macro_generated_target` (a hand-over is not a call)
    let graph = graph_of(&project, file, "generated_handed_over");
    assert_eq!(graph.stats.language["external_passed"], 1);
    assert!(!graph.stats.language.contains_key("macro_generated_target"));
    assert_eq!(breakdown(&graph).passed, 0);

    // a local is no site: only the two calls through a value of function type
    let graph = graph_of(&project, file, "locals");
    assert!(!graph.stats.language.contains_key("external_passed"));
    assert_eq!(breakdown(&graph).reasons["function_typed_value"], 2);

    // through a type parameter, a trait's required method (D44): a hand-over is not a call, so no edge at all (not a passed one, not an unresolved one),
    // counted `signature_passed`; its answer is still open
    let graph = graph_of(&project, file, "through_a_parameter");
    assert!(!graph.edges.iter().any(|edge| edge.passed));
    let summary = breakdown(&graph);
    assert_eq!((summary.passed, summary.unresolved), (0, 0));
    assert_eq!(summary.signature_passed, 1);
    assert_eq!(graph.stats.language["signature_passed"], 1);
    assert_eq!(graph.stats.language["open_type_param"], 1);
}

/// What step 2 built, as the counters of a graph: a call to a function a project macro made, and to a built-in derive's method, are `External`, named, and
/// counted `macro_generated_target` once per call; an unexpandable macro is `macro_not_expanded` once and loses what is in its arguments.
#[test]
fn generated_targets_derives_and_unexpanded_macros_are_counted() {
    let project = policy();
    let file = "src/macros.rs";
    // two calls to `by_macro`, made by a project macro
    let graph = graph_of(&project, file, "calls_made_functions");
    assert_eq!(graph.stats.language["macro_generated_target"], 2);
    assert_eq!(breakdown(&graph).externals, 2);
    // the derive's `default` and `clone`: written nowhere, their source the trait's declaration in `core`
    let graph = graph_of(&project, file, "derived_methods");
    assert_eq!(graph.stats.language["macro_generated_target"], 2);
    // a function written by hand and called is not one
    let graph = graph_of(&project, file, "project_body");
    assert!(!graph.stats.language.contains_key("macro_generated_target"));
    // the arguments of an unexpandable macro: no call, one count, and no `unknown_*` reason for what was inside
    for (qualname, calls) in [
        ("unknown_around_a_call", 0),
        ("unknown_in_unknown", 1),
        ("unknown_in_known", 0),
    ] {
        let graph = graph_of(&project, file, qualname);
        assert_eq!(graph.stats.language["macro_not_expanded"], 1, "{qualname}");
        let summary = breakdown(&graph);
        assert_eq!(summary.macro_not_expanded, 1);
        assert_eq!(summary.unresolved, 0, "{qualname}");
        assert_eq!(summary.calls, calls, "{qualname}");
    }
}

/// One `macro_not_expanded` per written place (the rule of a repeated argument's one site): `both!(unknown!(f()))` is one lost call written once; two calls of a
/// project macro that holds an unknown one are two losses.
#[test]
fn an_unexpanded_macro_is_counted_once_per_written_place() {
    let project = policy();
    let file = "src/macros.rs";
    let count =
        |qualname: &str| graph_of(&project, file, qualname).stats.language["macro_not_expanded"];
    assert_eq!(count("unknown_in_a_repeated_argument"), 1);
    assert_eq!(count("unknown_in_a_project_macros_body"), 2);
    assert_eq!(count("unknown_around_a_call"), 1);
}

/// A call written in a project macro's body as an argument of an external macro is a site at the project macro (the `upmap_once` rule): its tree has the
/// callee, which was dropped without a count before.
#[test]
fn a_project_macros_call_inside_an_external_macro_is_in_the_tree() {
    let project = policy();
    let file = "src/macros.rs";
    for qualname in [
        "project_macro_around_external",
        "two_project_levels",
        "argument_through_external",
    ] {
        let graph = graph_of(&project, file, qualname);
        check_invariants(&graph);
        assert_eq!(breakdown(&graph).calls, 1, "{qualname}");
        let shown = text(&graph);
        assert!(shown.contains("\n  g\n"), "{qualname}: {shown}");
    }
}

/// A graph of a complete load has no `warning_*` and no `*_skipped`: the keys are absent when 0.
#[test]
fn a_clean_load_adds_nothing() {
    let project = policy();
    let graph = graph(&project, "src/calls.rs", "plain_calls", 0).unwrap();
    assert!(
        graph
            .stats
            .language
            .keys()
            .all(|key| !key.starts_with("warning_") && !key.ends_with("_skipped")),
        "{:?}",
        graph.stats.language
    );
}

fn graph_of(project: &Project, file: &str, qualname: &str) -> Graph {
    graph(project, file, qualname, 0).unwrap_or_else(|| panic!("{file}:{qualname}"))
}
