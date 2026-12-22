//! The key a call passes (`docs/03-typescript/12-context-layer/06-tc2-functions-through-parameters.md` §5), proved in the crate. `Precision::Precise` turns the
//! layer on with `Caps::BUILT` (`PARAMS`); the tests here turn it on with `with_layer(Some(Caps::PARAMS))` so they name the bit they prove. Since step 5a
//! the layer draws: where the engine says "a function-typed value" and the key says which functions, the site calls each of them. Every other edge is the
//! engine's, and the contexts split by key.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use analyzer_core::graph::{ContextId, EdgeTo, Graph};
use analyzer_core::solve::{Budget, Cancel, Lang, Solver, Target};

use super::*;
use crate::env::{
    MODULE_READS_MODULE, VARIABLE_ADDED_TO_ENGINE, VARIABLE_ASSIGNED_MORE_THAN_ONCE,
    VARIABLE_ROUNDS_CAPPED, VARIABLE_WRITE_UNMODELLED,
};
use crate::nested::VALUE_WIDENED_DEPTH;
use crate::value::Value;

const STYLE: MarkerStyle<'static> = MarkerStyle {
    label: "ID",
    placement: analyzer_core::edit::Placement::Docstring,
};

const ZEROS: [u8; 16] = [0; 16];
const A: [u8; 16] = [
    93, 46, 87, 96, 216, 61, 155, 17, 211, 86, 34, 118, 74, 224, 161, 128,
];
const B: [u8; 16] = [
    172, 21, 36, 62, 234, 108, 51, 149, 129, 38, 137, 144, 112, 95, 31, 68,
];
const HANDLER: [u8; 16] = [
    63, 169, 7, 244, 195, 117, 63, 232, 189, 253, 184, 232, 224, 101, 115, 200,
];
const OTHER: [u8; 16] = [
    182, 165, 153, 246, 90, 12, 30, 220, 138, 89, 219, 215, 130, 124, 131, 66,
];
const UNKNOWN_A: [u8; 16] = [
    64, 110, 214, 97, 245, 134, 207, 177, 242, 253, 50, 72, 57, 215, 243, 92,
];
/// `Pair.constructor`'s key: `a` for `cb`, and the `Pair` being built as its `this` (TC5 step 4b: its `super(cb)` hands its `this` on).
const PAIR_A: [u8; 16] = [
    132, 24, 216, 190, 222, 195, 193, 154, 199, 60, 142, 11, 252, 82, 171, 134,
];
const ANON: [u8; 16] = [
    227, 59, 111, 114, 81, 178, 31, 219, 156, 77, 31, 52, 186, 66, 183, 107,
];
const A_OR_B: [u8; 16] = [
    55, 225, 1, 109, 241, 243, 47, 117, 120, 129, 24, 217, 191, 92, 235, 3,
];

fn open(fixture: &str) -> Sem {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture);
    Sem::open(&root, Path::new("src/main.ts")).unwrap()
}

/// What a measured solve asks and keeps (`06-tc2` §10, step 4b). Test-only.
#[derive(Default)]
pub(super) struct Measure {
    /// Every key data `key_of` made, with its callee, after the mask and before interning (so anonymous functions are still told apart).
    pub(super) bound: Vec<(DefId, KeyData)>,
}

impl TypeScript<'_> {
    /// The test-only hook of `walk::key_of`: records `data`, what `bind` made (relevance already applied), and returns it.
    pub(crate) fn measured(&self, callee: DefId, data: KeyData) -> KeyData {
        self.measure.borrow_mut().bound.push((callee, data.clone()));
        data
    }
}

/// The graph under `main`, with the layer as `layer` says.
fn solve<'p>(sem: &'p Sem, layer: Option<Caps>) -> (Solver<TypeScript<'p>>, Graph) {
    let main = sem.entry("src/main.ts", "main", 0, STYLE).unwrap();
    solve_from(sem, main, layer)
}

/// The graph from `func`, with the layer as `layer` says; the solver keeps what it walked and bound.
fn solve_from<'p>(
    sem: &'p Sem,
    func: Func<'p>,
    layer: Option<Caps>,
) -> (Solver<TypeScript<'p>>, Graph) {
    let (solver, graph, _) = solve_timed(sem, func, layer);
    (solver, graph)
}

/// `solve_from`, and how long `graph_within` alone took.
fn solve_timed<'p>(
    sem: &'p Sem,
    func: Func<'p>,
    layer: Option<Caps>,
) -> (Solver<TypeScript<'p>>, Graph, Duration) {
    let lang = TypeScript::new(sem, STYLE).with_layer(layer);
    let start = start_of(&lang, func);
    let mut solver = Solver::new(lang, limits());
    let began = Instant::now();
    let graph = solver.graph_within(&[start], &Budget::default(), &Cancel::new());
    (solver, graph, began.elapsed())
}

fn on() -> Option<Caps> {
    Some(Caps::PARAMS)
}

/// Each def's qualname and the sorted digests of its contexts.
fn contexts(graph: &Graph) -> BTreeMap<String, Vec<[u8; 16]>> {
    let mut found: BTreeMap<String, Vec<[u8; 16]>> = BTreeMap::new();
    for context in &graph.contexts {
        let name = graph.def(&context.id.func).unwrap().qname.clone();
        found.entry(name).or_default().push(context.id.digest);
    }
    for digests in found.values_mut() {
        digests.sort();
    }
    found
}

/// What `contexts` should say, from `(qname, digests)` pairs written as in the design (each list sorted here, as arrays).
fn expected(pairs: &[(&str, &[[u8; 16]])], zeros_for: &[&str]) -> BTreeMap<String, Vec<[u8; 16]>> {
    let mut found: BTreeMap<String, Vec<[u8; 16]>> = BTreeMap::new();
    for (name, digests) in pairs {
        let mut digests = digests.to_vec();
        digests.sort();
        found.insert((*name).to_owned(), digests);
    }
    for name in zeros_for {
        found.insert((*name).to_owned(), vec![ZEROS]);
    }
    found
}

/// The edges of a graph as `from | callee text | target`, digests and keys set aside, once each: what a reader of a fixture sees. The callee text is read
/// from the fixture's file by the site's range, relative to the def (the way `common::edges_as_text` does for the integration tests).
fn readable(fixture: &str, graph: &Graph) -> BTreeSet<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture);
    graph
        .edges
        .iter()
        .map(|edge| {
            let from = graph.def(&edge.from.func).unwrap();
            let text = std::fs::read_to_string(root.join(&from.file)).unwrap();
            let callee = &text[(from.range.start + edge.site.start) as usize
                ..(from.range.start + edge.site.end) as usize];
            let name = |id: &analyzer_core::graph::StableDef| graph.def(id).unwrap().qname.clone();
            let to = match &edge.to {
                EdgeTo::Context(id, _) if edge.passed => format!("pass {}", name(&id.func)),
                EdgeTo::Context(id, _) => format!("call {}", name(&id.func)),
                EdgeTo::Construct { class, init, .. } => format!(
                    "construct {} {}",
                    name(class),
                    init.as_ref()
                        .map_or("no init".to_owned(), |id| name(&id.func))
                ),
                EdgeTo::External(external, _) => {
                    format!("external {} {}", external.package, external.name)
                }
                EdgeTo::Unresolved(reason) => format!("unresolved {}", reason.as_str()),
                other => panic!("an edge this test does not know: {other:?}"),
            };
            format!("{} | {callee} | {to}", name(&edge.from.func))
        })
        .collect()
}

/// `base`, less the lines of `removed` (each must be there) and plus the lines of `added`: the graph with the layer on, written from the graph with it off.
fn changed(base: BTreeSet<String>, removed: &[&str], added: &[&str]) -> BTreeSet<String> {
    let mut found = base;
    for line in removed {
        assert!(
            found.remove(*line),
            "the layer-off graph has no edge `{line}`"
        );
    }
    for line in added {
        assert!(
            found.insert((*line).to_owned()),
            "`{line}` was already there"
        );
    }
    found
}

#[test]
fn two_callers_make_two_contexts_and_each_draws_its_own_callback() {
    let fixture = "tests/fixtures/context/callback-two-callers";
    let sem = open(fixture);
    let (_, with) = solve(&sem, on());
    let (_, without) = solve(&sem, None);
    assert_eq!(
        contexts(&with),
        expected(
            &[("run", &[A, B])],
            &["main", "first", "second", "again", "a", "b"]
        )
    );
    assert_eq!(with.contexts.len(), 8);
    assert_eq!(without.contexts.len(), 7);
    // the one open edge of the graph is the call of `cb`, which is `a` under one key and `b` under the other
    assert_eq!(
        readable(fixture, &with),
        changed(
            readable(fixture, &without),
            &["run | cb | unresolved function_typed_value"],
            &["run | cb | call a", "run | cb | call b"]
        )
    );
    // and each context has its own: `run` under `a` calls `a` only
    for (digest, callee) in [(A, "a"), (B, "b")] {
        let calls: Vec<String> = with
            .edges
            .iter()
            .filter(|edge| {
                edge.from.digest == digest && with.def(&edge.from.func).unwrap().qname == "run"
            })
            .map(|edge| written_edge(&edge.to))
            .collect();
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert!(calls[0].starts_with("call"), "{calls:?}");
        assert!(
            calls[0].contains(&format!("qname: \"{callee}\"")),
            "{calls:?}"
        );
    }
}

#[test]
fn a_key_passes_through_a_parameter() {
    let fixture = "tests/fixtures/context/callback-passed-through";
    let sem = open(fixture);
    let (_, with) = solve(&sem, on());
    let (_, without) = solve(&sem, None);
    assert_eq!(
        contexts(&with),
        expected(
            &[("relay", &[HANDLER, OTHER]), ("each", &[HANDLER, OTHER])],
            &["main", "direct", "handler", "other"]
        )
    );
    assert_eq!(
        readable(fixture, &with),
        changed(
            readable(fixture, &without),
            &["each | f | unresolved function_typed_value"],
            &["each | f | call handler", "each | f | call other"]
        )
    );
}

/// What each context of the `keys` fixture should be, with `ignore`'s as `ignore_digests` says (the one thing relevance changes) and `Pair.constructor`'s as
/// `pair_digest` says (it holds a `this` only where the layer knows `INSTANCES`).
fn kinds(
    found: &BTreeMap<String, Vec<[u8; 16]>>,
    ignore_digests: &[[u8; 16]],
    pair_digest: [u8; 16],
) -> BTreeMap<String, Vec<[u8; 16]>> {
    let mut want = expected(
        &[
            // the spread, the conditional, the two arrows sharing one
            ("run", &[ZEROS, A_OR_B, ANON]),
            // a call that passes nothing has the open key since TC4 step 8-2c (D72: undefined is never kept in a key)
            ("opt", &[ZEROS]),
            ("withDefault", &[ZEROS]),
            // a rest parameter
            ("many", &[ZEROS]),
            // a `string` first
            ("second", &[UNKNOWN_A]),
            // a tagged template passes nothing
            ("tagged", &[ZEROS]),
            // `new Box(a)` and `Pair`'s `super(cb)` share `A`; `new Sub(b)` runs the inherited constructor with `B`. `Pair`'s own key no longer shares
            // `second`'s: from TC5 step 4b its `this` (the `Pair` being built) is in it, since `super(cb)` hands the `this` on
            ("Box.constructor", &[A, B]),
            ("Pair.constructor", &[pair_digest]),
            ("ignore", ignore_digests),
        ],
        &[],
    );
    for name in found.keys() {
        want.entry(name.clone()).or_insert_with(|| vec![ZEROS]);
    }
    want
}

#[test]
fn each_kind_of_argument_makes_its_key() {
    let fixture = "tests/fixtures/keys";
    let sem = open(fixture);
    let (_, with) = solve(&sem, on());
    let (_, without) = solve(&sem, None);
    let found = contexts(&with);
    // a parameter nothing reads still splits, until relevance (step 8)
    assert_eq!(found, kinds(&found, &[A, B], UNKNOWN_A));
    // what the key says about each parameter that is called, written by hand (the edges are a set, so a site under two keys is one line):
    //  - `run`: `a` or `b` (`either`), an arrow (`arrowOne`, `arrowTwo`), and the open key of the spread, which keeps the engine's answer
    //  - `Box.constructor`: `a` (`new Box(a)`, and `Pair`'s `super(cb)`) and `b` (`new Sub(b)`); `Pair.constructor`'s own key holds `a` and, from TC5 step 4b,
    //    its `this`, so it no longer shares `second`'s
    //  - `withDefault`: the default, `a`, for the call that passes nothing, beside the engine's answer (the open key, D72)
    //  - `second`: `a`, the second parameter, after a `string`
    //  - `opt`: nothing was passed, so the open key: the engine's answer, `function_typed_value`, stays (D72)
    //  - `many` (a rest parameter) and `tagged` (a template passes no arguments) keep the engine's answer
    assert_eq!(
        readable(fixture, &with),
        changed(
            readable(fixture, &without),
            &[
                "Box.constructor | cb | unresolved function_typed_value",
                "second | cb | unresolved function_typed_value",
            ],
            &[
                "Box.constructor | cb | call a",
                "Box.constructor | cb | call b",
                "run | cb | call a",
                "run | cb | call b",
                "run | cb | unresolved anonymous_function_called",
                "second | cb | call a",
                "withDefault | cb | call a",
            ]
        )
    );
}

/// Every entry of every row of the context table, and the `keys` fixture from its `main`: `(fixture folder, file, entry)`.
fn every_entry() -> Vec<(String, String, String)> {
    let mut entries = context_entries();
    entries.push((
        "tests/fixtures/keys".to_owned(),
        "src/main.ts".to_owned(),
        "main".to_owned(),
    ));
    entries
}

#[test]
fn the_bit_off_is_the_layer_that_knows_nothing() {
    for (fixture, file, entry) in every_entry() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(&fixture);
        let sem = Sem::open(&root, Path::new(&file)).unwrap();
        let start = sem
            .entry(&file, &entry, 0, STYLE)
            .unwrap_or_else(|| panic!("{fixture}: no entry `{entry}`"));
        let (_, none) = solve_from(&sem, start, Some(Caps::empty()));
        let (_, off) = solve_from(&sem, start, None);
        assert_eq!(none, off, "{fixture} {entry}");
    }
}

/// With `LOCALS` off the layer is TC2 exactly (`Caps::PARAMS`): every entry of every row, written out whole, in `snapshots/context/locals-off.txt`. Blessed
/// before TC3 step 2 changed any code and never changed since: the proof that the bit off is the layer of TC2.
#[test]
fn the_locals_bit_off_is_tc2() {
    let mut text = String::new();
    for (fixture, file, entry) in every_entry() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(&fixture);
        let sem = Sem::open(&root, Path::new(&file)).unwrap();
        let start = sem
            .entry(&file, &entry, 0, STYLE)
            .unwrap_or_else(|| panic!("{fixture}: no entry `{entry}`"));
        let (_, graph) = solve_from(&sem, start, Some(Caps::PARAMS));
        text.push_str(&format!("== {fixture} {entry}\n{graph:?}\n"));
    }
    analyzer_testkit::expect_file(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots/context/locals-off.txt"),
        &text,
    );
}

/// With `CAPTURES` off the layer is step 2 exactly (`Caps::PARAMS | Caps::LOCALS`): every entry of every row, written out whole, in
/// `snapshots/context/captures-off.txt`. Blessed before TC3 step 3 part 2 changed any code and never changed since: the proof that the bit off is the layer of
/// step 2.
#[test]
fn the_captures_bit_off_is_step_2() {
    let mut text = String::new();
    for (fixture, file, entry) in every_entry() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(&fixture);
        let sem = Sem::open(&root, Path::new(&file)).unwrap();
        let start = sem
            .entry(&file, &entry, 0, STYLE)
            .unwrap_or_else(|| panic!("{fixture}: no entry `{entry}`"));
        let (_, graph) = solve_from(&sem, start, Some(Caps::PARAMS | Caps::LOCALS));
        text.push_str(&format!("== {fixture} {entry}\n{graph:?}\n"));
    }
    analyzer_testkit::expect_file(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots/context/captures-off.txt"),
        &text,
    );
}

/// With `MODULES` off the layer is step 3 exactly (`Caps::PARAMS | Caps::LOCALS | Caps::CAPTURES`): every entry of every row, written out whole, in
/// `snapshots/context/modules-off.txt`. Blessed before TC3 step 4 changed any code and never changed since: the proof that the bit off is the layer of
/// step 3.
#[test]
fn the_modules_bit_off_is_step_3() {
    let mut text = String::new();
    for (fixture, file, entry) in every_entry() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(&fixture);
        let sem = Sem::open(&root, Path::new(&file)).unwrap();
        let start = sem
            .entry(&file, &entry, 0, STYLE)
            .unwrap_or_else(|| panic!("{fixture}: no entry `{entry}`"));
        let (_, graph) = solve_from(
            &sem,
            start,
            Some(Caps::PARAMS | Caps::LOCALS | Caps::CAPTURES),
        );
        text.push_str(&format!("== {fixture} {entry}\n{graph:?}\n"));
    }
    analyzer_testkit::expect_file(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots/context/modules-off.txt"),
        &text,
    );
}

/// With `RELEVANCE` off the layer is step 5 exactly (`Caps::PARAMS | LOCALS | CAPTURES | MODULES`, `OBJECTS` is not yet): every entry of every row, written out whole, in
/// `snapshots/context/relevance-off.txt`. Blessed before TC3 step 6 changed any code and never changed since: the proof that the bit off is the layer of
/// step 5.
#[test]
fn the_relevance_bit_off_is_step_5() {
    let mut text = String::new();
    for (fixture, file, entry) in every_entry() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(&fixture);
        let sem = Sem::open(&root, Path::new(&file)).unwrap();
        let start = sem
            .entry(&file, &entry, 0, STYLE)
            .unwrap_or_else(|| panic!("{fixture}: no entry `{entry}`"));
        let (_, graph) = solve_from(
            &sem,
            start,
            Some(Caps::PARAMS | Caps::LOCALS | Caps::CAPTURES | Caps::MODULES),
        );
        text.push_str(&format!("== {fixture} {entry}\n{graph:?}\n"));
    }
    analyzer_testkit::expect_file(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots/context/relevance-off.txt"),
        &text,
    );
}

/// With `OBJECTS` off the layer is TC3 exactly (`Caps::PARAMS | Caps::LOCALS | Caps::CAPTURES | Caps::MODULES | Caps::RELEVANCE`): every entry of every row,
/// written out whole, in `snapshots/context/objects-off.txt`. Blessed before TC4 step 4 changed any code and never changed since: the proof that the bit
/// off is the layer of TC3, except TC5 step 6c-3, which lets relevance read the needs of a field's initializer (`Expr::Field`) as it read them through
/// `Expr::Def` before step 4c: `field-arrow-captures` gives `make` two contexts.
#[test]
fn the_objects_bit_off_is_tc3() {
    let mut text = String::new();
    for (fixture, file, entry) in every_entry() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(&fixture);
        let sem = Sem::open(&root, Path::new(&file)).unwrap();
        let start = sem
            .entry(&file, &entry, 0, STYLE)
            .unwrap_or_else(|| panic!("{fixture}: no entry `{entry}`"));
        let (_, graph) = solve_from(
            &sem,
            start,
            Some(Caps::PARAMS | Caps::LOCALS | Caps::CAPTURES | Caps::MODULES | Caps::RELEVANCE),
        );
        text.push_str(&format!("== {fixture} {entry}\n{graph:?}\n"));
    }
    analyzer_testkit::expect_file(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots/context/objects-off.txt"),
        &text,
    );
}

/// With `INSTANCES` off the layer is TC4 exactly (`Caps::PARAMS | Caps::LOCALS | Caps::CAPTURES | Caps::MODULES | Caps::RELEVANCE | Caps::OBJECTS`): every entry of
/// every row, written out whole, in `snapshots/context/instances-off.txt`. Blessed before TC5 step 2 changed any code and never changed since: the proof that the bit
/// off is the layer of TC4, except TC5 step 6c-2, which corrects the trust rule of OBJECTS: `trust-spread-before-object` gains `function_typed_value`,
/// and TC5 step 6c-3, which lets relevance read the needs of a field's initializer (`Expr::Field`) as it read them through `Expr::Def` before step 4c: `field-arrow-captures` gives `make` two contexts.
#[test]
fn the_instances_bit_off_is_tc4() {
    let mut text = String::new();
    for (fixture, file, entry) in every_entry() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(&fixture);
        let sem = Sem::open(&root, Path::new(&file)).unwrap();
        let start = sem
            .entry(&file, &entry, 0, STYLE)
            .unwrap_or_else(|| panic!("{fixture}: no entry `{entry}`"));
        let (_, graph) = solve_from(
            &sem,
            start,
            Some(
                Caps::PARAMS
                    | Caps::LOCALS
                    | Caps::CAPTURES
                    | Caps::MODULES
                    | Caps::RELEVANCE
                    | Caps::OBJECTS,
            ),
        );
        text.push_str(&format!("== {fixture} {entry}\n{graph:?}\n"));
    }
    analyzer_testkit::expect_file(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots/context/instances-off.txt"),
        &text,
    );
}

/// The entries of the three rows that TC6 step 6 changed, which `Caps::FILES` is for (D93): `module-call-initializer`, `module-reads-module` and
/// `module-import-cycle`.
fn step_6_entries() -> Vec<(String, String, String)> {
    let rows = [
        "/module-call-initializer",
        "/module-reads-module",
        "/module-import-cycle",
    ];
    let found: Vec<_> = every_entry()
        .into_iter()
        .filter(|(fixture, ..)| rows.iter().any(|row| fixture.ends_with(row)))
        .collect();
    for row in rows {
        assert!(
            found.iter().any(|(fixture, ..)| fixture.ends_with(row)),
            "the table has no row {row}"
        );
    }
    found
}

/// With `FILES` on (TC6 step 6, off until the cache, D93): the entries of its three rows, written out whole as the bit-off files are, in
/// `snapshots/context/files-on.txt`. Blessed on step 6 as built, before `FILES` was a bit of its own: what keeps that code alive while the bit is off.
#[test]
fn the_files_bit_on_is_step_6() {
    let mut text = String::new();
    for (fixture, file, entry) in step_6_entries() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(&fixture);
        let sem = Sem::open(&root, Path::new(&file)).unwrap();
        let start = sem
            .entry(&file, &entry, 0, STYLE)
            .unwrap_or_else(|| panic!("{fixture}: no entry `{entry}`"));
        let (_, graph) = solve_from(&sem, start, Some(Caps::BUILT | Caps::FILES));
        text.push_str(&format!("== {fixture} {entry}\n{graph:?}\n"));
    }
    analyzer_testkit::expect_file(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots/context/files-on.txt"),
        &text,
    );
}

/// Relevance moves no edge (`07-tc3`, "Relevance"): for every entry of every row, the edges with `RELEVANCE` on and off, each as (from def, site text, call /
/// pass / construct / external / unresolved target) without digests, are the same set, and the bit never makes more contexts. Only contexts merge.
#[test]
fn relevance_changes_no_edge() {
    let (mut fewer, mut same) = (0, 0);
    for (fixture, file, entry) in every_entry() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(&fixture);
        let sem = Sem::open(&root, Path::new(&file)).unwrap();
        let start = sem
            .entry(&file, &entry, 0, STYLE)
            .unwrap_or_else(|| panic!("{fixture}: no entry `{entry}`"));
        let (_, without) = solve_from(&sem, start, Some(Caps::BUILT - Caps::RELEVANCE));
        let (_, with) = solve_from(&sem, start, Some(Caps::BUILT));
        assert_eq!(
            readable(&fixture, &with),
            readable(&fixture, &without),
            "{fixture} {entry}: the edges"
        );
        assert!(
            with.contexts.len() <= without.contexts.len(),
            "{fixture} {entry}: {} contexts with the bit, {} without",
            with.contexts.len(),
            without.contexts.len()
        );
        if with.contexts.len() < without.contexts.len() {
            fewer += 1;
        } else {
            same += 1;
        }
    }
    eprintln!("{fewer} entries with fewer contexts, {same} with as many");
    assert!(fewer > 0, "the bit changed nothing anywhere");
}

/// The counters of the variables (`07-tc3` §3), per entry of every row, `(added to the engine, assigned more than once)`; an entry not listed counts 0 of
/// each, and a counter that is 0 is absent from the notes. Also: a write the table has no row for is counted once by the body that has it
/// (`local-write-unmodelled`'s `main`), and a body whose variables did not settle within the rounds' cap is counted too (no row of the table has one). With
/// `LOCALS` off nothing is counted at all. `value_widened_depth` (TC3 step 3) is counted where a closure nests past the depth limit: `capture-self`'s `main`
/// only, and with `CAPTURES` off nowhere. `module_reads_module` (TC3 step 4) is 1 on `module-reads-module`'s `main` and on both entries of
/// `module-import-cycle`, under `Caps::BUILT` too (D93); with `MODULES` off, or `FILES` on, nowhere.
#[test]
fn the_variable_counters_count_where_the_table_says() {
    for (fixture, file, entry) in every_entry() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(&fixture);
        let sem = Sem::open(&root, Path::new(&file)).unwrap();
        let start = sem
            .entry(&file, &entry, 0, STYLE)
            .unwrap_or_else(|| panic!("{fixture}: no entry `{entry}`"));
        let unmodelled =
            (fixture.ends_with("/local-write-unmodelled") && entry == "main").then_some(1);
        // what the engine named and the layer added to: `h()` under `const h = flag ? a : b`, and both calls of `let h = a; h(); h = b; h();`
        let (added, more_than_once) = match (fixture.rsplit('/').next().unwrap(), entry.as_str()) {
            ("local-either", "main") => (Some(1), None),
            ("local-assigned-twice", "main") => (Some(2), Some(2)),
            // `cb()` in the one context of `run` that `main` reaches, and in `run` itself: what was passed and one assignment
            ("callback-reassigned", "main" | "run") => (None, Some(1)),
            // `run(cb: typeof a)` called with `b`: the engine names `a`, the key holds `b`, so `main` adds `b`; asked at `run` the key is open and nothing is added
            ("callback-named-by-type", "main") => (Some(1), None),
            // TC3 step 4: `onSave()` under `const onSave = pick ? a : b` at the top of the file: the engine names `a`, the layer adds `b`. The others
            // (`module-let`, `-script`, `-const-imported`, `-reads-module`) have the engine's unresolved edge replaced, or kept, and nothing added
            ("module-const", "main") => (Some(1), None),
            // TC4 step 5: `s.save()` under `let s = {..}; s = {..}`: the ceiling reads through the member with `LOCALS` alone; with `OBJECTS` off nothing is added
            ("member-two-sources", "main") => (None, Some(1)),
            // TC4 step 6: `<C />` under `const C = flag ? A : B`: the engine names `A`, the layer adds `B`, as `local-either`
            ("props-tag-local", "main") => (Some(1), None),
            // TC4 step 7: `new C()` under `let C = class X {..}; C = TextWriter`: `C` is a variable assigned twice, as `member-two-sources`'s `s`
            ("class-as-value-reassigned", "main") => (None, Some(1)),
            _ => (None, None),
        };
        // TC3's layer: the rows of TC4 step 4 are read with `OBJECTS` on, and `the_counters_of_the_object_rows` (`tests/context.rs`) says what they count
        for (layer, unmodelled, added, more_than_once) in [
            (
                Caps::BUILT - Caps::OBJECTS - Caps::INSTANCES - Caps::RETURNS,
                unmodelled,
                added,
                more_than_once,
            ),
            (Caps::PARAMS, None, None, None),
        ] {
            let (solver, _) = solve_from(&sem, start, Some(layer));
            let said = |key: &str| solver.lang().notes.borrow().get(key).copied();
            let at = format!("{fixture} {entry} {layer:?}");
            assert_eq!(said(VARIABLE_WRITE_UNMODELLED), unmodelled, "{at}");
            assert_eq!(said(VARIABLE_ROUNDS_CAPPED), None, "{at}");
            // 8 evaluations of `next` past the limit, as TC3 step 3 counted; with `RELEVANCE` 6: `later`'s parameter reaches no call (it has no body), so the
            // argument `later(next)` is not evaluated for the key, and the two evaluations it made are not made
            let widened_depth = (layer.contains(Caps::CAPTURES)
                && fixture.ends_with("/capture-self")
                && entry == "main")
                .then_some(if layer.contains(Caps::RELEVANCE) {
                    6
                } else {
                    8
                });
            assert_eq!(said(VALUE_WIDENED_DEPTH), widened_depth, "{at}");
            assert_eq!(said(VARIABLE_ADDED_TO_ENGINE), added, "{at}");
            let reads_module = layer
                .contains(Caps::MODULES)
                .then(|| read_of_another_module(&fixture, &entry))
                .flatten();
            assert_eq!(said(MODULE_READS_MODULE), reads_module, "{at}");
            assert_eq!(
                said(VARIABLE_ASSIGNED_MORE_THAN_ONCE),
                more_than_once,
                "{at}"
            );
        }
        // the whole layer as `Precise` runs it says it too, `FILES` being off (D93); with `FILES` on the other file is asked and nothing is counted
        for (layer, reads_module) in [
            (Caps::BUILT, read_of_another_module(&fixture, &entry)),
            (Caps::BUILT | Caps::FILES, None),
        ] {
            let (solver, _) = solve_from(&sem, start, Some(layer));
            let said = solver
                .lang()
                .notes
                .borrow()
                .get(MODULE_READS_MODULE)
                .copied();
            assert_eq!(said, reads_module, "{fixture} {entry} {layer:?}");
        }
    }
}

/// How often `module_reads_module` is counted for an entry of the context table, in a layer that knows `MODULES` and does not ask files: in
/// `module-reads-module`'s `main`, `first`'s value reads `second`, a variable of another file, once, in the table of `one.ts`; in `module-import-cycle`, `x`
/// reads `y` or `y` reads `x`, whichever file the entry asks.
fn read_of_another_module(fixture: &str, entry: &str) -> Option<u64> {
    ((fixture.ends_with("/module-reads-module") && entry == "main")
        || fixture.ends_with("/module-import-cycle"))
    .then_some(1)
}

/// A target of the graph, written so that a graph's and a summary's can be compared.
fn written_edge(to: &EdgeTo) -> String {
    match to {
        EdgeTo::Context(id, _) => format!("call {:?} {:?}", id.func, id.digest),
        EdgeTo::Construct { class, init, .. } => format!(
            "construct {class:?} {:?}",
            init.as_ref().map(|id| (&id.func, id.digest))
        ),
        EdgeTo::External(external, _) => {
            format!("external {} {}", external.package, external.name)
        }
        EdgeTo::Unresolved(reason) => format!("unresolved {}", reason.as_str()),
        other => panic!("an edge this test does not know: {other:?}"),
    }
}

/// The context table of `docs/policy.md` ("With the context layer"), as `(fixture folder, file, entry)` for every entry of every row: the words in backticks
/// of the last cell of a row that names a fixture under `fixtures/context/`.
fn context_entries() -> Vec<(String, String, String)> {
    const TABLE: &str = include_str!("../../../../docs/policy.md");
    let mut found = Vec::new();
    for line in TABLE
        .lines()
        .filter(|line| line.contains("`fixtures/context/"))
    {
        let cell = line
            .trim_end()
            .trim_end_matches('|')
            .rsplit('|')
            .next()
            .unwrap_or("");
        let words: Vec<&str> = cell.split('`').skip(1).step_by(2).collect();
        assert!(words.len() > 2, "a row with no entry: {line}");
        for entry in &words[2..] {
            found.push((
                format!("tests/{}", words[0]),
                words[1].to_owned(),
                (*entry).to_owned(),
            ));
        }
    }
    found
}

#[test]
fn the_table_of_rows_is_read_whole() {
    // no count is written here: adding a row to the table must not need an edit of a test. What the table gives is checked against itself: every entry of
    // `every_entry` is one of the table's, and the `keys` fixture is the one added
    let entries = context_entries();
    assert!(!entries.is_empty(), "the table was not read");
    let every = every_entry();
    assert_eq!(every.len(), entries.len() + 1);
    assert_eq!(&every[..entries.len()], &entries[..]);
}

/// Nine functions through one conditional are more than a set holds: the one context of `run` that the graph walked has a key of no slot at all: a wide value is unknown in a key since TC4 step 8-2c (D72), and a key lists no trailing unknowns.
#[test]
fn nine_functions_make_a_wide_slot() {
    let sem = open("tests/fixtures/context/callback-wide");
    let pick = sem.entry("src/main.ts", "pick", 0, STYLE).unwrap();
    let (solver, graph) = solve_from(&sem, pick, on());
    let lang = solver.lang();
    let walked = lang.walked();
    let runs: Vec<_> = walked
        .iter()
        .filter(|(func, _)| graph.def(&sem.describe(*func, STYLE).id).unwrap().qname == "run")
        .collect();
    assert_eq!(runs.len(), 1, "one context of run");
    let data = lang.keys.borrow().data(runs[0].1).clone();
    assert!(data.params.is_empty(), "{:?}", data.params);
}

/// A context of `graph` walked alone, by a language that remembers nothing, has exactly the edges the graph has leaving it: what the solver kept for a context
/// is not what an earlier walk left in a cache. Run with `layer` (`Caps::BUILT` is the layer as `Precise` runs it), so what the walk adds beside the engine
/// is in the comparison too: the graph drops an edge that is there twice, a walk alone does not. `fixture` is opened on `file` and the graph is the one under
/// `entry`.
fn each_context_walked_alone(fixture: &str, file: &str, entry: &str, layer: Caps) -> usize {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture);
    let sem = Sem::open(&root, Path::new(file)).unwrap();
    let start = sem
        .entry(file, entry, 0, STYLE)
        .unwrap_or_else(|| panic!("{fixture}: no entry `{entry}`"));
    let (solver, graph) = solve_from(&sem, start, Some(layer));
    // with `FILES` on, a file's own code is walked for the values of its variables (TC6 step 6) and is not a node of the graph, and nor is a function only that walk calls
    // (`const handler = make()`: `make` is walked for its value, `main` never reaches it): what is left is every context the graph draws
    let walked: Vec<_> = solver
        .lang()
        .walked()
        .into_iter()
        .filter(|(func, _)| graph.def(&sem.describe(*func, STYLE).id).is_some())
        .collect();
    assert_eq!(walked.len(), graph.contexts.len(), "{fixture} {entry}");
    for (func, key) in &walked {
        let digest = solver.lang().digest(key);
        let mut id = ContextId::of(sem.describe(*func, STYLE).id);
        id.digest = digest;
        let mut in_graph: Vec<String> = graph
            .edges_from(&id)
            .iter()
            .map(|edge| format!("{:?} {} {}", edge.site, edge.passed, written_edge(&edge.to)))
            .collect();
        in_graph.sort();

        // a fresh language: nothing it remembers is the solver's
        let fresh = TypeScript::new(&sem, STYLE).with_layer(Some(layer));
        let data = solver.lang().keys.borrow().data(*key).clone();
        // a closure in the key is a number into the solver's table of capture lists: the fresh language starts with a copy of it
        *fresh.nested.borrow_mut() = solver.lang().nested.borrow().clone();
        let again = fresh.intern_key(data);
        assert_eq!(fresh.digest(&again), digest, "{fixture} {entry}");
        let summary = Lang::walk(&fresh, *func, &again, &Alone::new(&fresh), &Cancel::new());
        let name = |func: Func<'_>| sem.describe(func, STYLE).id;
        let digest_of = |key: &KeyId| fresh.digest(key);
        let mut alone: Vec<String> = Vec::new();
        for site in &summary.sites {
            for target in &site.targets {
                let (passed, text) = match target {
                    Target::Call(func, key) => (
                        site.passed,
                        format!("call {:?} {:?}", name(*func), digest_of(key)),
                    ),
                    Target::Construct { class, init } => (
                        false,
                        format!(
                            "construct {:?} {:?}",
                            name(*class),
                            init.as_ref()
                                .map(|(init, key)| (name(*init), digest_of(key)))
                        ),
                    ),
                    Target::External(external) => (
                        false,
                        format!("external {} {}", external.package, external.name),
                    ),
                    Target::Unresolved(reason) => {
                        (false, format!("unresolved {}", reason.as_str()))
                    }
                    _ => panic!("a target this test does not know"),
                };
                alone.push(format!("{:?} {passed} {text}", site.site));
            }
        }
        alone.sort();
        assert_eq!(
            in_graph,
            alone,
            "{fixture} {entry}: {:?} under {digest:?}",
            graph.def(&id.func).map(|def| &def.qname)
        );
    }
    walked.len()
}

/// What a context walked alone is asked for the value of another (TC6 step 4): the other is walked alone too, in the same fresh language, and its value is
/// kept. A context asked for while it is being walked is "nothing yet", as the solver answers. Enough for a program with no cycle among the calls whose values
/// are read; a cycle is step 5's.
struct Alone<'a, 'p> {
    lang: &'a TypeScript<'p>,
    running: std::cell::RefCell<Vec<(Func<'p>, KeyId)>>,
    kept: std::cell::RefCell<HashMap<(Func<'p>, KeyId), crate::calls::Ret>>,
}

impl<'a, 'p> Alone<'a, 'p> {
    fn new(lang: &'a TypeScript<'p>) -> Self {
        Alone {
            lang,
            running: Default::default(),
            kept: Default::default(),
        }
    }
}

impl<'p> analyzer_core::solve::Ask<TypeScript<'p>> for Alone<'_, 'p> {
    fn returns(&self, func: Func<'p>, key: &KeyId) -> Option<crate::calls::Ret> {
        if let Some(value) = self.kept.borrow().get(&(func, *key)) {
            return Some(value.clone());
        }
        if self.running.borrow().contains(&(func, *key)) {
            return Some(crate::calls::Ret::Func(Value::nothing()));
        }
        self.running.borrow_mut().push((func, *key));
        let summary = Lang::walk(self.lang, func, key, self, &Cancel::new());
        self.running.borrow_mut().pop();
        self.kept
            .borrow_mut()
            .insert((func, *key), summary.returns.clone());
        Some(summary.returns)
    }
}

#[test]
fn each_context_walked_alone_has_the_edges_of_the_graph() {
    // every entry of every row of the context table, and the `keys` fixture from its `main`
    let entries = every_entry();
    let mut contexts = 0;
    // a project whose calls go round a cycle needs the solver's rounds (`Alone` has none: a context asked while it runs is "nothing yet" for good, and a
    // context walked for a value is walked again by the rounds), so the four cycle rows are read by the context table instead
    let cycles = [
        "tests/fixtures/context/return-recursive",
        "tests/fixtures/context/return-cycle",
        "tests/fixtures/context/return-recursive-member",
        "tests/fixtures/context/return-self-object",
    ];
    for (fixture, file, entry) in entries
        .iter()
        .filter(|(f, ..)| !cycles.contains(&f.as_str()))
    {
        contexts += each_context_walked_alone(fixture, file, entry, Caps::BUILT);
    }
    // step 6's rows with `FILES` on, off by default (D93): there a file's own code is walked for values too, which the filter of drawn contexts leaves out
    for (fixture, file, entry) in step_6_entries() {
        each_context_walked_alone(&fixture, &file, &entry, Caps::BUILT | Caps::FILES);
    }
    eprintln!(
        "{} entries, {contexts} contexts walked alone",
        entries.len()
    );
}

/// A variable that holds an arrow and a function expression (`AnonArrow`, `AnonFunction`) is called at one site: the walk draws one
/// `anonymous_function_called` target there, not one for each anonymous member (which one is called is not said). A walk alone keeps doubles, so it sees it.
#[test]
fn one_anonymous_target_per_site() {
    let sem = open("tests/fixtures/context/anon-kinds-in-keys");
    let main = sem.entry("src/main.ts", "main", 0, STYLE).unwrap();
    let (solver, graph) = solve_from(&sem, main, Some(Caps::BUILT));
    let all_walks = solver.lang().walked();
    let walked: Vec<_> = all_walks
        .iter()
        .filter(|(func, _)| {
            graph.def(&sem.describe(*func, STYLE).id).unwrap().qname == "main.<locals>.h"
        })
        .collect();
    assert!(!walked.is_empty(), "h was not walked");
    for (func, key) in walked {
        let fresh = TypeScript::new(&sem, STYLE).with_layer(Some(Caps::BUILT));
        let data = solver.lang().keys.borrow().data(*key).clone();
        *fresh.nested.borrow_mut() = solver.lang().nested.borrow().clone();
        let again = fresh.intern_key(data);
        let summary = Lang::walk(&fresh, *func, &again, &Alone::new(&fresh), &Cancel::new());
        // `h` has one call site, `g()`
        assert_eq!(summary.sites.len(), 1, "the sites of h");
        let site = &summary.sites[0];
        let said: Vec<&str> = site
            .targets
            .iter()
            .map(|target| match target {
                Target::Unresolved(reason) => reason.as_str(),
                _ => "not unresolved",
            })
            .collect();
        assert_eq!(said, ["anonymous_function_called"], "the edges at g()");
    }
}

/// Over `counts`: the median and the 95th percentile by nearest rank (`sorted[(n - 1) / 2]`, `sorted[ceil(0.95 n) - 1]`), the greatest, and how many
/// are 8 or more and 64 or more. All zeros for none.
fn spread(mut counts: Vec<usize>) -> Spread {
    counts.sort_unstable();
    let n = counts.len();
    if n == 0 {
        return Spread::default();
    }
    Spread {
        median: counts[(n - 1) / 2],
        p95: counts[(95 * n).div_ceil(100) - 1],
        max: counts[n - 1],
        at_least_8: counts.iter().filter(|count| **count >= 8).count(),
        at_least_64: counts.iter().filter(|count| **count >= 64).count(),
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Spread {
    median: usize,
    p95: usize,
    max: usize,
    at_least_8: usize,
    at_least_64: usize,
}

#[test]
fn the_distribution_is_by_nearest_rank() {
    assert_eq!(
        spread((1..=20).collect()),
        Spread {
            median: 10,
            p95: 19,
            max: 20,
            at_least_8: 13,
            at_least_64: 0
        }
    );
    assert_eq!(spread(vec![]), Spread::default());
    assert_eq!(
        spread(vec![64]),
        Spread {
            median: 64,
            p95: 64,
            max: 64,
            at_least_8: 1,
            at_least_64: 1
        }
    );
}

#[test]
fn relevance_and_the_bind_record_on_keys() {
    let sem = open("tests/fixtures/keys");
    let main = sem.entry("src/main.ts", "main", 0, STYLE).unwrap();
    let def_of = |qname: &str| sem.def_id(sem.entry("src/main.ts", qname, 0, STYLE).unwrap());
    let (run, ignore, pair) = (def_of("run"), def_of("ignore"), def_of("Pair.constructor"));

    // with relevance: `ignore`'s parameter is never read, so its two calls share one context
    let (_, masked) = solve_from(&sem, main, Some(Caps::BUILT));
    let found = contexts(&masked);
    assert_eq!(found, kinds(&found, &[ZEROS], PAIR_A));

    // without it: what `bind` made, before interning, told apart by the arrows
    let (solver, graph) = solve_from(&sem, main, Some(Caps::BUILT - Caps::RELEVANCE));
    let distinct = |def: DefId| {
        let measure = solver.lang().measure.borrow();
        measure
            .bound
            .iter()
            .filter(|(callee, _)| *callee == def)
            .map(|(_, data)| data.clone())
            .collect::<HashSet<KeyData>>()
            .len()
    };
    assert_eq!(distinct(run), 4);
    assert_eq!(contexts(&graph)["run"].len(), 3);
    assert_eq!(distinct(ignore), 2);

    let lang = TypeScript::new(&sem, STYLE).with_layer(Some(Caps::BUILT));
    // the flags of the parameters, then `this` (the last flag of `relevant`, TC5 step 4): only `Pair.constructor` passes it on, in `super(cb)` (step 4b)
    let read = |def: DefId| {
        let mut flags = World::relevant(&lang, def).to_vec();
        let this = flags.pop().expect("a flag for `this`");
        (flags, this)
    };
    assert_eq!(read(ignore), (vec![false], false));
    assert_eq!(read(run), (vec![true], false));
    assert_eq!(read(pair), (vec![false, true], true));
}

/// TC4 step 4e-c (D69): relevance follows the assignments of a capable row only. In `relevance-through-data-row`, `g({ n }: { n: number; h: () => void })` reads
/// only the data member `n` into a row declared `number` and calls `log(n)`: its parameter reaches no call, so `g` has one context for its two callers. `f(cb)`
/// does `const n: number = cb.length`, which hands `cb.length` over (D22, a sink older than this rule): `cb` stays relevant and `f` keeps its two contexts.
#[test]
fn a_parameter_reaching_only_a_data_typed_row_is_not_relevant() {
    let sem = open("tests/fixtures/context/relevance-through-data-row");
    let main = sem.entry("src/main.ts", "main", 0, STYLE).unwrap();
    let def_of = |qname: &str| sem.def_id(sem.entry("src/main.ts", qname, 0, STYLE).unwrap());
    let (f, g) = (def_of("f"), def_of("g"));
    let (_, graph) = solve_from(&sem, main, Some(Caps::BUILT));
    assert_eq!(contexts(&graph)["g"].len(), 1);
    assert_eq!(contexts(&graph)["f"].len(), 2);
    let lang = TypeScript::new(&sem, STYLE).with_layer(Some(Caps::BUILT));
    // each flag of a parameter, then the one of `this` (TC5 step 4)
    assert_eq!(World::relevant(&lang, g).to_vec(), [false, false]);
    assert_eq!(World::relevant(&lang, f).to_vec(), [true, false]);
}

/// TC4 step 4e-a (D69, a value before a type): a parameter declared as data holds the function a cast handed it. `lied(cb: string, …)` is called with
/// `handler as any` from `liar` and with `"x"` from `honest`: two contexts, and the one from `liar` holds `handler` in slot 0 (the other keeps slot 0 unknown, as
/// every caller that passes data does).
#[test]
fn a_cast_function_reaches_a_data_typed_parameter() {
    let sem = open("tests/fixtures/context/param-data-holds-function");
    let def_of = |qname: &str| sem.def_id(sem.entry("src/main.ts", qname, 0, STYLE).unwrap());
    let (lied, handler) = (def_of("lied"), def_of("handler"));
    let lang = TypeScript::new(&sem, STYLE).with_layer(Some(Caps::BUILT));
    let starts: Vec<_> = ["liar", "honest"]
        .iter()
        .map(|name| start_of(&lang, sem.entry("src/main.ts", name, 0, STYLE).unwrap()))
        .collect();
    let mut solver = Solver::new(lang, limits());
    let graph = solver.graph_within(&starts, &Budget::default(), &Cancel::new());
    assert_eq!(contexts(&graph)["lied"].len(), 2);
    let slots: HashSet<Value> = solver
        .lang()
        .measure
        .borrow()
        .bound
        .iter()
        .filter(|(callee, _)| *callee == lied)
        .map(|(_, data)| data.params[0].clone())
        .collect();
    assert_eq!(
        slots,
        HashSet::from([Value::of([One::Fn(handler)], false), Value::unknown()])
    );
    // and each context of `lied` draws what its key holds: `handler` and `noop` for the one `liar` makes, `noop` alone for the one `honest` makes
    let mut drawn: BTreeMap<[u8; 16], BTreeSet<String>> = BTreeMap::new();
    for edge in &graph.edges {
        if graph.def(&edge.from.func).unwrap().qname != "lied" {
            continue;
        }
        let EdgeTo::Context(callee, _) = &edge.to else {
            panic!("`lied` draws a call: {edge:?}")
        };
        drawn
            .entry(edge.from.digest)
            .or_default()
            .insert(graph.def(&callee.func).unwrap().qname.clone());
    }
    let mut drawn: Vec<Vec<String>> = drawn
        .into_values()
        .map(|callees| callees.into_iter().collect())
        .collect();
    drawn.sort();
    assert_eq!(drawn, [vec!["handler", "noop"], vec!["noop"]]);
}

/// TC4 step 4c: a key keeps only what can reach a call (`for_key`). In `object-data-members` the objects of the first two calls of `report` hold only data, so both
/// are `{}` not complete and the two calls reach one context; the third holds `save` and has its own; the fourth holds only an unknown member (`Date.now()`), which
/// is dropped too (step 4c-fix), so it is the first's key. With the objects bit off no object is in a key and `report`
/// has one context.
#[test]
fn data_members_make_no_context() {
    let sem = open("tests/fixtures/context/object-data-members");
    let (_, on) = solve(&sem, Some(Caps::BUILT));
    assert_eq!(contexts(&on)["report"].len(), 2);
    let mut calls: Vec<(u32, [u8; 16])> = on
        .edges
        .iter()
        .filter(|edge| on.def(&edge.from.func).unwrap().qname == "main")
        .filter_map(|edge| match &edge.to {
            EdgeTo::Context(id, _) if on.def(&id.func).unwrap().qname == "report" => {
                Some((edge.site.start, id.digest))
            }
            _ => None,
        })
        .collect();
    calls.sort();
    assert_eq!(calls.len(), 4);
    assert_eq!(
        calls[0].1, calls[1].1,
        "{{ a: 1 }} and {{ b: 2 }} are one key"
    );
    assert_ne!(calls[1].1, calls[2].1, "{{ c: 3, f: save }} has its own");
    // `d` is unknown, and an unknown member is dropped too (step 4c-fix): `{ d: Date.now() }` is the same key
    assert_eq!(calls[3].1, calls[0].1, "{{ d: Date.now() }} is one key too");

    let (_, off) = solve(&sem, Some(Caps::BUILT - Caps::OBJECTS - Caps::INSTANCES));
    assert_eq!(contexts(&off)["report"].len(), 1);
}

/// `object_opened_by_method` (`08-tc4` §10, step 4d, D68), as each row of the method rows says it, with the entry the row's snapshot is of: counted where a
/// called method may write the object it is a member of, so the rows that move are the rows that count; never with `Caps::OBJECTS` off.
#[test]
fn object_opened_by_method_is_counted() {
    use crate::eval::OBJECT_OPENED_BY_METHOD;
    // (row, file, entry, whether the rule opens a read there)
    let rows = [
        ("method-writes-this", "src/main.ts", "main", true),
        ("method-through-parameter", "src/main.ts", "main", true),
        ("method-this-calls-this", "src/main.ts", "main", true),
        ("method-unknown-member", "src/main.ts", "main", true),
        ("method-anon-member", "src/main.tsx", "App", true),
        ("method-reads-this", "src/main.ts", "main", false),
        ("method-arrow-member", "src/main.ts", "main", false),
        ("method-arrow-def", "src/main.ts", "main", false),
        ("method-uncalled", "src/main.ts", "main", false),
        ("anon-kinds-in-keys", "src/main.ts", "main", false),
    ];
    for (id, file, entry, opens) in rows {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/context")
            .join(id);
        let sem = Sem::open(&root, Path::new(file)).unwrap();
        let start = sem.entry(file, entry, 0, STYLE).unwrap();
        let said = |layer: Caps| {
            // `solve_from` does not run `finish`, which copies the notes into `Stats.language`: the notes are what it would copy
            let (solver, _) = solve_from(&sem, start, Some(layer));
            let notes = solver.lang().notes.borrow();
            notes.get(OBJECT_OPENED_BY_METHOD).copied()
        };
        let on = said(Caps::BUILT);
        if opens {
            assert!(on.is_some_and(|count| count >= 1), "{id}: {on:?}");
        } else {
            assert_eq!(on, None, "{id}");
        }
        assert_eq!(
            said(Caps::BUILT - Caps::OBJECTS - Caps::INSTANCES),
            None,
            "{id} off"
        );
    }
}

/// The memos of `needs` and `relevance` are kept per bit (`08-tc4` §10, step 4): one `Sem` that serves a request with `OBJECTS` off and then one with it on (or the
/// other way) gives each the graph a fresh `Sem` gives with that layer. Where the bit changes the graph (`tour`'s `lineE`: `back` reads `props` only through a
/// member) a memo filled by the other request would show.
#[test]
fn the_memos_are_kept_per_bit() {
    let rows = [
        ("tests/fixtures/context/tour", "src/tour.tsx", "lineE"),
        (
            "tests/fixtures/context/props-nested-handler",
            "src/main.tsx",
            "main",
        ),
    ];
    let off = Caps::BUILT - Caps::OBJECTS - Caps::INSTANCES;
    for (fixture, file, entry) in rows {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture);
        let graph_of = |sem: &Sem, layer: Caps| {
            let start = sem
                .entry(file, entry, 0, STYLE)
                .unwrap_or_else(|| panic!("{fixture}: no entry `{entry}`"));
            solve_from(sem, start, Some(layer)).1
        };
        let fresh = |layer: Caps| graph_of(&Sem::open(&root, Path::new(file)).unwrap(), layer);
        let (fresh_off, fresh_on) = (fresh(off), fresh(Caps::BUILT));
        assert_ne!(fresh_off, fresh_on, "{fixture}: the bit changes this graph");
        for order in [[off, Caps::BUILT], [Caps::BUILT, off]] {
            let sem = Sem::open(&root, Path::new(file)).unwrap();
            for layer in order {
                let want = if layer == off { &fresh_off } else { &fresh_on };
                assert_eq!(
                    &graph_of(&sem, layer),
                    want,
                    "{fixture} {layer:?} in {order:?}"
                );
            }
        }
    }
}

/// The contexts of each function of a graph, through `spread`, and the qname of the first def (in `graph.defs` order) that has the most.
fn per_function(graph: &Graph) -> (Spread, String) {
    let mut counts: HashMap<&analyzer_core::graph::StableDef, usize> = HashMap::new();
    for context in &graph.contexts {
        *counts.entry(&context.id.func).or_default() += 1;
    }
    let most = counts.values().copied().max().unwrap_or(0);
    let name = graph
        .defs
        .iter()
        .find(|def| counts.get(&def.id).copied() == Some(most))
        .map(|def| def.qname.clone())
        .unwrap_or_default();
    (spread(counts.into_values().collect()), name)
}

/// The distinct `bind` results of each callee, through `spread`, and the qname of the callee with the smallest `DefId` among those with the most.
fn per_callee(sem: &Sem, bound: &[(DefId, KeyData)]) -> (Spread, String) {
    let mut sets: HashMap<DefId, HashSet<&KeyData>> = HashMap::new();
    for (callee, data) in bound {
        sets.entry(*callee).or_default().insert(data);
    }
    let most = sets.values().map(HashSet::len).max().unwrap_or(0);
    let name = sets
        .iter()
        .filter(|(_, set)| set.len() == most)
        .map(|(def, _)| *def)
        .min()
        .and_then(|def| sem.func(def))
        .map(|func| sem.describe(func, STYLE).qname)
        .unwrap_or_default();
    (spread(sets.values().map(HashSet::len).collect()), name)
}

/// An object cut to the members read: those members, and whether the object was complete.
type CutObject = (Vec<(Box<str>, Value)>, bool);

/// One parameter slot of a key in its cut form (`08-tc4` §10, step 8): what the slot holds that is not an object, and each object it holds reduced to the
/// members the callee reads, with whether the object was complete.
#[derive(Debug, PartialEq, Eq, Hash)]
struct CutSlot {
    rest: Value,
    objects: Vec<CutObject>,
}

/// A `KeyData` in its cut form: the cut slots, and the captured list as it is.
type CutForm = (Vec<CutSlot>, Box<[(VarId, Value)]>);

/// For each parameter `i` of `callee`, the names `m` of the `Member(Param(i), m)` its table reads (`needs::each_expr`, objects on). `None` when the callee
/// has no table: it reads nothing we can see, and its keys are not cut.
fn reads(lang: &TypeScript<'_>, callee: DefId) -> Option<Vec<BTreeSet<Box<str>>>> {
    let flow = World::flow(lang, callee)?;
    let mut found: Vec<BTreeSet<Box<str>>> = vec![BTreeSet::new(); flow.params.len()];
    crate::needs::each_expr(
        &flow,
        crate::needs::Reads {
            objects: true,
            instances: false,
        },
        &mut |expr| {
            if let Expr::Member(inner, name) = expr
                && let Expr::Param(i) = **inner
                && let Some(set) = found.get_mut(i as usize)
            {
                set.insert(name.clone());
            }
        },
    );
    Some(found)
}

/// `data` in its cut form: in each slot, every top-level object keeps only the members `reads` has for that slot (a slot past the list keeps none), and the
/// objects go in a list sorted by their written form and without repeats (a `Value` has no order of its own). A wide slot stays as it is. With no `reads`
/// the key is counted as it is: the slot's value whole, no objects taken out.
fn cut_form(
    lang: &TypeScript<'_>,
    data: &KeyData,
    reads: Option<&Vec<BTreeSet<Box<str>>>>,
) -> CutForm {
    let slots = data
        .params
        .iter()
        .enumerate()
        .map(|(i, value)| {
            let Some(reads) = reads else {
                return CutSlot {
                    rest: value.clone(),
                    objects: Vec::new(),
                };
            };
            if value.is_wide() {
                return CutSlot {
                    rest: value.clone(),
                    objects: Vec::new(),
                };
            }
            let rest = Value::of(
                value
                    .known()
                    .iter()
                    .copied()
                    .filter(|one| !matches!(one, One::Object(_))),
                value.is_open(),
            );
            let read = reads.get(i);
            let mut objects: Vec<CutObject> = value
                .known()
                .iter()
                .filter_map(|one| match one {
                    One::Object(id) => Some(World::object_data(lang, *id)),
                    _ => None,
                })
                .map(|object| {
                    let members = object
                        .members
                        .iter()
                        .filter(|(name, _)| read.is_some_and(|read| read.contains(name)))
                        .cloned()
                        .collect();
                    (members, object.complete)
                })
                .collect();
            objects.sort_by_cached_key(|object| format!("{object:?}"));
            objects.dedup();
            CutSlot { rest, objects }
        })
        .collect();
    (slots, data.captured.clone())
}

/// The distinct cut forms of each callee's `bind` results (`cut_form`).
fn member_cut_sets(
    lang: &TypeScript<'_>,
    bound: &[(DefId, KeyData)],
) -> HashMap<DefId, HashSet<CutForm>> {
    let mut table: HashMap<DefId, Option<Vec<BTreeSet<Box<str>>>>> = HashMap::new();
    let mut sets: HashMap<DefId, HashSet<CutForm>> = HashMap::new();
    for (callee, data) in bound {
        let read = table.entry(*callee).or_insert_with(|| reads(lang, *callee));
        sets.entry(*callee)
            .or_default()
            .insert(cut_form(lang, data, read.as_ref()));
    }
    sets
}

/// `per_callee` after the cut: how many distinct key datas each callee would have if each object in a key kept only the members the callee reads, through
/// `spread`, and the qname of the callee with the smallest `DefId` among those with the most. The ceiling of step 8b.
fn member_cut_per_callee(
    lang: &TypeScript<'_>,
    sem: &Sem,
    bound: &[(DefId, KeyData)],
) -> (Spread, String) {
    let sets = member_cut_sets(lang, bound);
    let most = sets.values().map(HashSet::len).max().unwrap_or(0);
    let name = sets
        .iter()
        .filter(|(_, set)| set.len() == most)
        .map(|(def, _)| *def)
        .min()
        .and_then(|def| sem.func(def))
        .map(|func| sem.describe(func, STYLE).qname)
        .unwrap_or_default();
    (spread(sets.values().map(HashSet::len).collect()), name)
}

/// The sum over callees of the distinct key datas, before (`bind`) and after the cut (`member-cut`).
fn distinct_totals(lang: &TypeScript<'_>, bound: &[(DefId, KeyData)]) -> (usize, usize) {
    let mut sets: HashMap<DefId, HashSet<&KeyData>> = HashMap::new();
    for (callee, data) in bound {
        sets.entry(*callee).or_default().insert(data);
    }
    let bind = sets.values().map(HashSet::len).sum();
    let cut = member_cut_sets(lang, bound)
        .values()
        .map(HashSet::len)
        .sum();
    (bind, cut)
}

/// The two numbers of `Dialog`-like callees: the distinct key datas of `callee` and its distinct cut forms.
#[cfg(test)]
fn counts_of(lang: &TypeScript<'_>, callee: DefId) -> (usize, usize) {
    let measure = lang.measure.borrow();
    let one: HashSet<&KeyData> = measure
        .bound
        .iter()
        .filter(|(def, _)| *def == callee)
        .map(|(_, data)| data)
        .collect();
    let cut = member_cut_sets(lang, &measure.bound)
        .remove(&callee)
        .map_or(0, |set| set.len());
    (one.len(), cut)
}

#[test]
fn the_member_cut_counts_one_dialog() {
    for (fixture, callee, want) in [
        ("props-unread-member", "Dialog", (2, 1)),
        ("props-member-call", "Panel", (1, 1)),
    ] {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/context")
            .join(fixture);
        let sem = Sem::open(&root, Path::new("src/main.tsx")).unwrap();
        let main = sem.entry("src/main.tsx", "main", 0, STYLE).unwrap();
        let def = sem.def_id(sem.entry("src/main.tsx", callee, 0, STYLE).unwrap());
        let (solver, _) = solve_from(&sem, main, Some(Caps::BUILT));
        assert_eq!(
            counts_of(solver.lang(), def),
            want,
            "{fixture}: key datas and cut forms of {callee}"
        );
        let measure = solver.lang().measure.borrow();
        let (spread, _) = member_cut_per_callee(solver.lang(), &sem, &measure.bound);
        assert_eq!(spread.max, want.1, "{fixture}: the most cut forms");
    }
}

/// Step 8-2a: the keys of `Dialog` in `props-unread-member` are two, and the JSON that prints them names the function each holds.
#[test]
fn the_keys_of_dialog_are_printed() {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/context/props-unread-member");
    let sem = Sem::open(&root, Path::new("src/main.tsx")).unwrap();
    let main = sem.entry("src/main.tsx", "main", 0, STYLE).unwrap();
    let (solver, _) = solve_from(&sem, main, Some(Caps::BUILT));
    let lang = solver.lang();
    let mut keys: Vec<KeyId> = Vec::new();
    for (func, key) in &lang.walked() {
        if sem.describe(*func, STYLE).qname == "Dialog" && !keys.contains(key) {
            keys.push(*key);
        }
    }
    let mut json: Vec<String> = keys.iter().map(|key| lang.key_json(*key)).collect();
    json.sort();
    json.dedup();
    assert_eq!(json.len(), 2, "{json:#?}");
    assert_eq!(json.iter().filter(|text| text.contains("openA")).count(), 1);
    assert_eq!(json.iter().filter(|text| text.contains("openB")).count(), 1);
    assert!(
        json.iter()
            .all(|text| !(text.contains("openA") && text.contains("openB")))
    );
}

fn print_spread(label: &str, (spread, name): &(Spread, String)) {
    println!(
        "             {label} median {}  p95 {}  max {} ({name})  >=8 {}  >=64 {}",
        spread.median, spread.p95, spread.max, spread.at_least_8, spread.at_least_64
    );
}

/// `TS_MEASURE_KEYS_OF=<qname>[,<qname>…]`: for each name, in the order given, the distinct keys of the contexts walked of the functions with that qname
/// (`describe(func).qname`, e.g. `createTypeChecker.<locals>.checkTypeRelatedTo`), each as the JSON its digest is made from, sorted. Step 8-2a.
fn print_keys_of(lang: &TypeScript<'_>, sem: &Sem) {
    let Ok(list) = std::env::var("TS_MEASURE_KEYS_OF") else {
        return;
    };
    for qname in list.split(',').filter(|name| !name.is_empty()) {
        let mut keys: Vec<KeyId> = Vec::new();
        for (func, key) in &lang.walked() {
            if sem.describe(*func, STYLE).qname == qname && !keys.contains(key) {
                keys.push(*key);
            }
        }
        let mut lines: Vec<String> = keys.iter().map(|key| lang.key_json(*key)).collect();
        lines.sort();
        println!("             keys of {qname}: {}", lines.len());
        for line in lines {
            println!("               {line}");
        }
    }
}

/// N6 (`06-tc2` §10, step 4b) on a real project: for each entry of a sample file, three solves of its whole graph (off, on without `RELEVANCE`, on with it) and how many
/// contexts per function the keys make, and, for the full layer, how many of them would stay if each object in a key kept only the members the callee reads
/// (the ceiling of step 8b, `08-tc4` §10). `cargo test --release -p typescript-analysis --lib measure_contexts -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement on a real project, driven by TS_MEASURE_ROOT and TS_MEASURE_SAMPLE"]
fn measure_contexts() {
    let (Ok(root), Ok(sample)) = (
        std::env::var("TS_MEASURE_ROOT"),
        std::env::var("TS_MEASURE_SAMPLE"),
    ) else {
        eprintln!(
            "set TS_MEASURE_ROOT (the project) and TS_MEASURE_SAMPLE (a file of `<file>\t<qualname>[\t<occurrence>]` lines)"
        );
        return;
    };
    let text = std::fs::read_to_string(&sample).expect("the sample file can be read");
    let mut entries: Vec<(String, String, u16)> = Vec::new();
    for line in text
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
    {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields[..] {
            [file] => eprintln!("skipped, a file entry: {file}"),
            [file, qualname] => entries.push((file.to_owned(), qualname.to_owned(), 0)),
            [file, qualname, occurrence] => entries.push((
                file.to_owned(),
                qualname.to_owned(),
                occurrence
                    .parse()
                    .unwrap_or_else(|_| panic!("a sample line with a bad occurrence: {line:?}")),
            )),
            _ => panic!("a sample line with too many fields: {line:?}"),
        }
    }
    let first = entries.first().expect("the sample has an entry");
    let project = Project::open(Path::new(&root), Path::new(&first.0)).unwrap();
    let sem = &project.sem;
    for (file, qualname, occurrence) in &entries {
        let func = sem
            .entry(file, qualname, *occurrence, STYLE)
            .unwrap_or_else(|| panic!("no entry: {file}\t{qualname}\t{occurrence}"));
        println!("== {file} {qualname}");
        for (label, layer) in [
            ("off      ", None),
            ("on       ", Some(Caps::BUILT - Caps::RELEVANCE)),
            ("relevance", Some(Caps::BUILT)),
        ] {
            let (solver, graph, took) = solve_timed(sem, func, layer);
            println!(
                "  {label}  contexts {}  walks {}  cuts {:?}  {:.1} ms",
                graph.contexts.len(),
                solver.lang().walked().len(),
                graph.stats.cuts,
                took.as_secs_f64() * 1000.0
            );
            if layer.is_some() {
                print_spread("per function  ", &per_function(&graph));
                print_spread(
                    "bind per callee",
                    &per_callee(sem, &solver.lang().measure.borrow().bound),
                );
                if layer == Some(Caps::BUILT) {
                    let measure = solver.lang().measure.borrow();
                    print_spread(
                        "member-cut     ",
                        &member_cut_per_callee(solver.lang(), sem, &measure.bound),
                    );
                    let (bind, cut) = distinct_totals(solver.lang(), &measure.bound);
                    println!("             total distinct keys: bind {bind}  member-cut {cut}");
                    print_keys_of(solver.lang(), sem);
                }
            }
        }
    }
}

/// `return-cycle` entered from `mainA` and from `mainB` (TC6 step 5, `09-return-values` §11.1 and 3b's note on `member_order`): the contexts of `a`, `b`, `work` and
/// `other`, their digests and every edge that leaves them, are the same from both entries. The order the walks run in differs (the value walks start at a different
/// function), and so does the number each object or capture list is given in the request's tables; nothing that is drawn or digested may depend on it.
#[test]
fn a_cycle_gives_the_same_contexts_and_edges_from_every_entry() {
    let sem = open("tests/fixtures/context/return-cycle");
    let side = |entry: &str| -> (BTreeMap<String, Vec<[u8; 16]>>, Vec<String>) {
        let start = sem.entry("src/main.ts", entry, 0, STYLE).unwrap();
        let (_, graph) = solve_from(&sem, start, Some(Caps::BUILT));
        let mut found = contexts(&graph);
        found.retain(|name, _| ["a", "b", "work", "other"].contains(&name.as_str()));
        let mut edges: Vec<String> = Vec::new();
        for context in &graph.contexts {
            let name = &graph.def(&context.id.func).unwrap().qname;
            if !found.contains_key(name) {
                continue;
            }
            for edge in graph.edges_from(&context.id) {
                edges.push(format!(
                    "{name} {:?} {:?} {} {}",
                    context.id.digest,
                    edge.site,
                    edge.passed,
                    written_edge(&edge.to)
                ));
            }
        }
        edges.sort();
        (found, edges)
    };
    let (from_a, edges_a) = side("mainA");
    let (from_b, edges_b) = side("mainB");
    assert_eq!(from_a.len(), 4, "{from_a:?}");
    assert_eq!(from_a, from_b);
    assert_eq!(edges_a, edges_b);
}

/// TC6 step 6 (`Caps::FILES`), `module-import-cycle`: two files whose variables read each other are one group, so what a file's context gives back does not
/// depend on which of the two was asked first (`09-return-values` §5). `callX` asks `a.ts` first and `callY` asks `b.ts` first; in the two solves the contexts of `work` and
/// `other` (their digests and edges) and the two files' own code (digest, sites, and the value of each of its variables) are the same.
#[test]
fn an_import_cycle_gives_the_same_answer_from_either_entry() {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/context/module-import-cycle");
    let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
    // what a solve says of the contexts of `work`, `other` and the two files' code
    let sem = &sem;
    let seen = |entry: &str| -> Vec<String> {
        let start = sem.entry("src/main.ts", entry, 0, STYLE).unwrap();
        let (mut solver, graph) = solve_from(sem, start, Some(Caps::BUILT | Caps::FILES));
        let mut found = Vec::new();
        for context in &graph.contexts {
            let qname = &graph.def(&context.id.func).unwrap().qname;
            if qname == "work" || qname == "other" {
                let mut edges: Vec<String> = graph
                    .edges_from(&context.id)
                    .iter()
                    .map(|edge| {
                        format!("{:?} {} {}", edge.site, edge.passed, written_edge(&edge.to))
                    })
                    .collect();
                edges.sort();
                found.push(format!("{qname} {:?} {edges:?}", context.id.digest));
            }
        }
        for file in ["src/a.ts", "src/b.ts"] {
            let func = sem.file_entry(file).unwrap();
            let digest = solver.lang().digest(&KeyId::OPEN);
            let summary = solver.summary(func, &KeyId::OPEN, &Cancel::new());
            let sites: Vec<String> = summary
                .sites
                .iter()
                .flat_map(|site| {
                    site.targets.iter().map(move |target| match target {
                        Target::Call(func, _) => {
                            format!("{:?} call {:?}", site.site, sem.describe(*func, STYLE).id)
                        }
                        _ => format!("{:?} other", site.site),
                    })
                })
                .collect();
            found.push(format!(
                "{file} {digest:?} {sites:?} {:?} {:?}",
                summary.returns, summary.cut
            ));
        }
        found
    };
    let from_x = seen("callX");
    let from_y = seen("callY");
    assert_eq!(from_x, from_y);
    // and it is not the empty answer: both files give back their variables (`Ret::File`), both functions are reached, each file's two variables hold both
    for file in ["src/a.ts", "src/b.ts"] {
        assert!(
            from_x
                .iter()
                .any(|line| line.starts_with(file) && line.contains("File(")),
            "{from_x:?}"
        );
    }
    assert!(
        from_x.iter().any(|line| line.starts_with("work ")),
        "{from_x:?}"
    );
    assert!(
        from_x.iter().any(|line| line.starts_with("other ")),
        "{from_x:?}"
    );
}
