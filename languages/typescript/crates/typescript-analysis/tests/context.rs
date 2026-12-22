//! The context table (`languages/typescript/docs/policy.md`, "With the context layer"): every row names a project under `tests/fixtures/context/` and the
//! entries built from it, and has a snapshot of what each gives with the layer off and with it on, in `snapshots/context/<row>.txt`. A phase of the layer
//! flips the "on" half of a snapshot; the "off" half never changes. The properties of `common::context` that hold with the layer on hold on every row.

mod common;

use std::path::{Path, PathBuf};

use analyzer_testkit::expect_file;
use analyzer_testkit::graph::check_invariants;
use common::context::{a_context_is_a_function_of_its_key, never_fewer_edges};
use common::{
    Row, STYLE, call_graph, call_graph_and_walk, edges_as_text, render_graph, rows, split_policy,
    tests_dir,
};
use typescript_analysis::testing::Walked;
use typescript_analysis::{
    Budget, Cancel, Cut, EdgeTo, Entry, Graph, Limits, Options, Precision, Project, Session, Site,
    StableDef, Status,
};

const TABLE: &str = include_str!("../../../docs/policy.md");

fn context_table() -> String {
    split_policy(TABLE).1
}

fn snapshot_path(id: &str) -> PathBuf {
    tests_dir()
        .join("snapshots/context")
        .join(format!("{id}.txt"))
}

/// What is wrong with a table, one sentence for each: a row with no fixture, a fixture that is not there, no snapshot, a fixture no row names, a snapshot
/// no row builds. `tour.flow.txt` is not a row's snapshot (`src/sem/flow/tests.rs` writes it), nor are `locals-off.txt`, `captures-off.txt`, `modules-off.txt`, `relevance-off.txt`, `objects-off.txt` and `instances-off.txt` (`calls/keyed.rs` writes them: every entry with `LOCALS`, `CAPTURES`, `MODULES`, `RELEVANCE`, `OBJECTS`, then `INSTANCES`, off), nor is `files-on.txt` (the same file: step 6's entries with `FILES` on).
fn problems(table: &str, tests: &Path) -> Vec<String> {
    let rows = rows(table);
    let mut found = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for row in &rows {
        if row.id.is_empty() || seen.contains(&row.id.as_str()) {
            found.push(format!("row `{}`: the id is empty or used twice", row.id));
        }
        seen.push(&row.id);
        let Some(root) = row.words.first() else {
            found.push(format!("row `{}`: no fixture", row.id));
            continue;
        };
        if !tests.join(root).exists() {
            found.push(format!(
                "row `{}`: the fixture `{root}` is not there",
                row.id
            ));
            continue;
        }
        if row.words.len() < 3 {
            found.push(format!(
                "row `{}`: it needs a folder, a file and an entry",
                row.id
            ));
            continue;
        }
        if !tests.join(root).join(&row.words[1]).is_file() {
            found.push(format!(
                "row `{}`: the file `{}` is not in `{root}`",
                row.id, row.words[1]
            ));
        }
        if !tests
            .join("snapshots/context")
            .join(format!("{}.txt", row.id))
            .is_file()
        {
            found.push(format!("row `{}`: no snapshot", row.id));
        }
    }
    if let Ok(dir) = std::fs::read_dir(tests.join("fixtures/context")) {
        let mut folders: Vec<String> = dir
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        folders.sort();
        for folder in folders {
            let named = format!("fixtures/context/{folder}");
            if !rows
                .iter()
                .any(|row| row.words.first().is_some_and(|word| *word == named))
            {
                found.push(format!("no row names the fixture `{named}`"));
            }
        }
    }
    if let Ok(dir) = std::fs::read_dir(tests.join("snapshots/context")) {
        let mut names: Vec<String> = dir
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| {
                name.ends_with(".txt")
                    && !name.ends_with(".flow.txt")
                    && name != "locals-off.txt"
                    && name != "captures-off.txt"
                    && name != "modules-off.txt"
                    && name != "relevance-off.txt"
                    && name != "objects-off.txt"
                    && name != "instances-off.txt"
                    && name != "files-on.txt"
            })
            .collect();
        names.sort();
        for name in names {
            let id = name.trim_end_matches(".txt");
            if !rows.iter().any(|row| row.id == id && row.words.len() > 2) {
                found.push(format!("snapshot `{name}`: no row of the table builds it"));
            }
        }
    }
    found
}

fn precise() -> Options {
    let mut options = Options::new(STYLE);
    options.precision = Precision::Precise;
    options
}

/// What a walk knew, with only these emptied sites (`Walked` is non_exhaustive: outside its crate it is made by `Default` and then assigned).
fn walked_with(emptied: Vec<(StableDef, Site)>) -> Walked {
    let mut walked = Walked::default();
    walked.emptied = emptied;
    walked
}

/// The graphs of one entry of a row, the layer off and on, and what the walk of the "on" graph knew (the sites it emptied and replaced).
fn graphs_of(project: &Project, row: &Row, entry: &str) -> (Graph, Graph, Walked) {
    let file = &row.words[1];
    let entry = Entry::Def {
        qualname: entry,
        occurrence: 0,
    };
    let make = |options: &Options| {
        let (graph, walked) = call_graph_and_walk(project, file, &entry, options, &Cancel::new())
            .unwrap_or_else(|| panic!("row `{}`: no def `{entry:?}` in {file}", row.id));
        check_invariants(&graph);
        (graph, walked)
    };
    let (off, _) = make(&common::engine_options());
    let (on, walked) = make(&precise());
    (off, on, walked)
}

fn open_row(row: &Row) -> (PathBuf, Project) {
    let root = tests_dir().join(&row.words[0]);
    let project = common::open_fixture(&root, Path::new(&row.words[1]))
        .unwrap_or_else(|error| panic!("row `{}`: {error:?}", row.id));
    (root, project)
}

/// What a row gives: for each entry, the graph with the layer off, then with it on, each as `common::render_graph` writes it.
fn render(row: &Row) -> String {
    let (root, project) = open_row(row);
    let mut out = String::new();
    for entry in &row.words[2..] {
        let (off, on, _) = graphs_of(&project, row, entry);
        out.push_str(&format!("== {entry}\n-- off\n"));
        out.push_str(&render_graph(&off, &root));
        out.push_str("-- on\n");
        out.push_str(&render_graph(&on, &root));
    }
    out
}

fn context_rows() -> Vec<Row> {
    rows(&context_table())
        .into_iter()
        .filter(|row| row.words.len() > 2)
        .collect()
}

/// How many entries the table gives (the words of a row after its folder and file): what a test that goes through every entry compares its count with.
fn table_entries() -> usize {
    context_rows().iter().map(|row| row.words.len() - 2).sum()
}

/// `function_typed_value` and the four `function_typed_value_from_*` that split it (`function_typed_origins.rs`) say one thing in two ways: the total is the
/// edges drawn, the four are what the walks counted. A walk counts where its context is drawn (`09-return-values` §5.1), so they agree on every request, also on
/// one with a budget, where contexts are walked for their value and not drawn.
#[test]
fn the_origins_add_up_to_the_total_on_every_entry_at_every_depth() {
    const ORIGINS: [&str; 4] = [
        "function_typed_value_from_parameter",
        "function_typed_value_from_call_result",
        "function_typed_value_from_this",
        "function_typed_value_from_other",
    ];
    let mut wrong = Vec::new();
    let mut entries = 0;
    let mut with_some = 0;
    for row in context_rows() {
        let root = tests_dir().join(&row.words[0]);
        let file = &row.words[1];
        let session = Session::open_with(
            &root,
            Path::new(file),
            precise(),
            common::fixture_stubs(&root),
        )
        .unwrap_or_else(|error| panic!("row `{}`: {error:?}", row.id));
        for entry in &row.words[2..] {
            entries += 1;
            for depth in [Some(1), Some(2), None] {
                let graph = session
                    .graph(
                        file,
                        &Entry::Def {
                            qualname: entry,
                            occurrence: 0,
                        },
                        &Budget::new(depth, None),
                        &Cancel::new(),
                    )
                    .unwrap_or_else(|| panic!("row `{}`: no def `{entry}` in {file}", row.id));
                let language = |key: &str| graph.stats.language.get(key).copied().unwrap_or(0);
                let total = language("function_typed_value");
                let split = ORIGINS.map(language);
                with_some += usize::from(total > 0);
                if split.iter().sum::<u64>() != total {
                    wrong.push(format!(
                        "row `{}`, `{entry}`, depth {depth:?}: {split:?} of {total}",
                        row.id
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(entries, table_entries());
    assert!(with_some > 5, "only {with_some} requests have one");
}

#[test]
fn every_context_row_has_a_fixture_and_a_snapshot() {
    let found = problems(&context_table(), &tests_dir());
    assert!(found.is_empty(), "{}", found.join("\n"));
    assert!(!rows(&context_table()).is_empty(), "the table was not read");
}

#[test]
fn the_check_finds_a_missing_fixture_a_fixture_without_a_row_and_a_stale_snapshot() {
    let table = "| row | what | fixture |\n|---|---|---|\n| `gone` | x | y | `fixtures/context/gone` `src/a.ts` `f` |\n";
    let found = problems(table, &tests_dir());
    assert!(
        found
            .iter()
            .any(|p| p.contains("the fixture `fixtures/context/gone` is not there")),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|p| p.contains("no row names the fixture `fixtures/context/tour`")),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|p| p.contains("snapshot `tour.txt`: no row of the table builds it")),
        "{found:?}"
    );
    assert!(
        !found.iter().any(|p| p.contains("tour.flow.txt")),
        "{found:?}"
    );
}

#[test]
fn every_context_row_gives_its_snapshot() {
    // every row is compared, and the ones that differ are named together at the end (each diff is printed as it is found)
    let mut differ = Vec::new();
    for row in context_rows() {
        let compared = std::panic::catch_unwind(|| {
            expect_file(&snapshot_path(&row.id), &render(&row));
        });
        if compared.is_err() {
            differ.push(row.id.clone());
        }
    }
    assert!(differ.is_empty(), "rows that differ: {differ:?}");
}

#[test]
fn every_context_row_gives_the_same_text_twice() {
    for row in context_rows() {
        assert_eq!(render(&row), render(&row), "row `{}`", row.id);
    }
}

#[test]
fn the_properties_hold_on_every_context_row() {
    let mut found = Vec::new();
    let mut compared = 0;
    for row in context_rows() {
        let (_, project) = open_row(&row);
        let (mut offs, mut ons) = (Vec::new(), Vec::new());
        for entry in &row.words[2..] {
            let (off, on, walked) = graphs_of(&project, &row, entry);
            for problem in never_fewer_edges(&off, &on, &walked) {
                found.push(format!("row `{}` `{entry}`: {problem}", row.id));
            }
            offs.push(off);
            ons.push(on);
            compared += 1;
        }
        for graphs in [&offs, &ons] {
            let graphs: Vec<&Graph> = graphs.iter().collect();
            for problem in a_context_is_a_function_of_its_key(&graphs) {
                found.push(format!("row `{}`: {problem}", row.id));
            }
        }
    }
    assert!(compared > 0, "no entry was compared");
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The tour's `lineA`, the layer off: three edges, which the next tests take apart.
fn line_a() -> (PathBuf, Graph) {
    let root = tests_dir().join("fixtures/context/tour");
    let project = Project::open(&root, Path::new("src/tour.tsx")).unwrap();
    let graph = call_graph(
        &project,
        "src/tour.tsx",
        &Entry::Def {
            qualname: "lineA",
            occurrence: 0,
        },
        &common::engine_options(),
        &Cancel::new(),
    )
    .unwrap();
    (root, graph)
}

fn index_of(graph: &Graph, root: &Path, text: &str) -> usize {
    let lines = edges_as_text(graph, root);
    lines
        .iter()
        .position(|line| line == text)
        .unwrap_or_else(|| panic!("no edge `{text}` in {lines:?}"))
}

#[test]
fn each_property_finds_what_it_is_for() {
    let (root, g) = line_a();
    assert_eq!(
        edges_as_text(&g, &root),
        [
            "each | f | unresolved function_typed_value",
            "lineA | each | call each",
            "lineA | encode | pass encode",
        ]
    );
    let call = index_of(&g, &root, "lineA | each | call each");
    let pass = index_of(&g, &root, "lineA | encode | pass encode");
    let open = index_of(&g, &root, "each | f | unresolved function_typed_value");

    let mut h = g.clone();
    h.edges.remove(call);

    // never_fewer_edges
    assert!(never_fewer_edges(&g, &g, &walked_with(vec![])).is_empty());
    assert!(!never_fewer_edges(&g, &h, &walked_with(vec![])).is_empty());
    // an unresolved answer replaced by a function
    let mut k = g.clone();
    k.edges[open].to = g.edges[pass].to.clone();
    assert!(never_fewer_edges(&g, &k, &walked_with(vec![])).is_empty());
    // another function at the same site: the site still has an edge, so only check (a) can see it
    let mut m = g.clone();
    m.edges[call].to = g.edges[pass].to.clone();
    let found = never_fewer_edges(&g, &m, &walked_with(vec![]));
    assert!(
        found
            .iter()
            .any(|p| p.contains("is not in the graph with the layer on")),
        "{found:?}"
    );
    assert!(
        !found.iter().any(|p| p.contains("has no edge")),
        "{found:?}"
    );

    // the one allowed loss: a site the walk lists as emptied (its callee is only `undefined`), and only when `default` had no answer there
    let each_site = (g.edges[open].from.func.clone(), g.edges[open].site);
    let call_site = (g.edges[call].from.func.clone(), g.edges[call].site);
    let mut lost = g.clone();
    lost.edges.remove(open);
    assert!(never_fewer_edges(&g, &lost, &walked_with(vec![each_site])).is_empty());
    let found = never_fewer_edges(&g, &lost, &walked_with(vec![]));
    assert!(found.iter().any(|p| p.contains("has no edge")), "{found:?}");
    // another site is listed: the lost one is still reported, and so is the listed one, which had an answer
    let found = never_fewer_edges(&g, &lost, &walked_with(vec![call_site.clone()]));
    assert!(found.iter().any(|p| p.contains("has no edge")), "{found:?}");
    assert!(
        found
            .iter()
            .any(|p| p.contains("where the graph with the layer off has an answer")),
        "{found:?}"
    );
    // a site that had an answer is reported even when it is listed
    let mut answered = g.clone();
    answered.edges.remove(call);
    let found = never_fewer_edges(&g, &answered, &walked_with(vec![call_site]));
    assert!(found.iter().any(|p| p.contains("has no edge")), "{found:?}");
    assert!(
        found.iter().any(|p| p.contains("has an answer")),
        "{found:?}"
    );

    // the allowance of a replaced site names the engine's defs: `default` calls `X` and `Y` at one site, `precise` only `Z`, and the record says `X` was
    // replaced by `Z`. The lost edge to `X` is allowed, the one to `Y` is not (a record is made by a real walk: `Replaced` is non_exhaustive, so the one
    // of `instance-base-class` is taken and its fields are set)
    let row = context_rows()
        .into_iter()
        .find(|row| row.id == "instance-base-class")
        .expect("the row instance-base-class");
    let (_, project) = open_row(&row);
    let (_, _, real) = graphs_of(&project, &row, "main");
    let mut record = real.replaced.first().expect("a replaced site").clone();
    let template = g.edges[call].clone();
    let edge_to = |def: &str| {
        let mut edge = template.clone();
        let EdgeTo::Context(id, _) = &mut edge.to else {
            panic!("the call of lineA is to a context")
        };
        id.func = StableDef::Marked(def.to_owned());
        edge
    };
    let def_of = |name: &str| StableDef::Marked(name.to_owned());
    let graph_of =
        |edges: Vec<_>| Graph::new(Vec::new(), Vec::new(), Vec::new(), edges, g.stats.clone());
    record.func = template.from.func.clone();
    record.site = template.site;
    record.engine = vec![def_of("X")];
    record.by = vec![def_of("Z")];
    let mut replaced = Walked::default();
    replaced.replaced = vec![record];
    let default = graph_of(vec![edge_to("X"), edge_to("Y")]);
    let precise = graph_of(vec![edge_to("Z")]);
    let found: Vec<String> = never_fewer_edges(&default, &precise, &replaced)
        .into_iter()
        .filter(|problem| problem.contains("is not in the graph with the layer on"))
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("\"Y\""), "{found:?}");

    // a_context_is_a_function_of_its_key
    assert!(a_context_is_a_function_of_its_key(&[&g, &g]).is_empty());
    let found = a_context_is_a_function_of_its_key(&[&g, &k]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("`each`"), "{found:?}");
    // a context that is not finished in a graph is not compared there
    let mut c = g.clone();
    let each = c.edges[open].from.clone();
    for context in &mut c.contexts {
        if context.id == each {
            context.status = typescript_analysis::Status::Frontier;
        }
    }
    c.edges.remove(open);
    assert!(a_context_is_a_function_of_its_key(&[&g, &c]).is_empty());
}

/// TC5 step 4c-3: a replacement of a class field's initializer may name no function (`by` empty, a certain write the layer cannot follow), and then the site must have
/// an `Unresolved` edge with the layer on; a record of a method may not. (Check (d) and `replaced_away`, `common::context`.)
#[test]
fn a_field_record_with_no_def_needs_an_unresolved_edge() {
    let (root, g) = line_a();
    let lines = edges_as_text(&g, &root);
    let call = index_of(&g, &root, "lineA | each | call each");
    let open = index_of(&g, &root, "each | f | unresolved function_typed_value");
    assert_eq!(lines.len(), 3);
    let row = context_rows()
        .into_iter()
        .find(|row| row.id == "instance-base-class")
        .expect("the row instance-base-class");
    let (_, project) = open_row(&row);
    let (_, _, real) = graphs_of(&project, &row, "main");
    let mut record = real.replaced.first().expect("a replaced site").clone();
    let template = g.edges[call].clone();
    let def_of = |name: &str| StableDef::Marked(name.to_owned());
    let mut to_x = template.clone();
    let EdgeTo::Context(id, _) = &mut to_x.to else {
        panic!("the call of lineA is to a context")
    };
    id.func = def_of("X");
    // an `Unresolved` edge at the same site, of the caller of the record
    let mut unresolved = g.edges[open].clone();
    unresolved.from = template.from.clone();
    unresolved.site = template.site;
    let graph_of =
        |edges: Vec<_>| Graph::new(Vec::new(), Vec::new(), Vec::new(), edges, g.stats.clone());
    record.func = template.from.func.clone();
    record.site = template.site;
    record.engine = vec![def_of("X")];
    record.by = Vec::new();
    let mut walked = Walked::default();
    let default = graph_of(vec![to_x]);
    let none = |found: &[String]| {
        !found
            .iter()
            .any(|problem| problem.contains("no def to replace with"))
    };
    let lost = |found: &[String]| {
        found
            .iter()
            .any(|problem| problem.contains("is not in the graph with the layer on"))
    };
    // a field record, nothing at the site: reported twice over (no def named, and the engine's edge is lost)
    record.field = true;
    walked.replaced = vec![record.clone()];
    let found = never_fewer_edges(&default, &graph_of(vec![]), &walked);
    assert!(!none(&found) && lost(&found), "{found:?}");
    // with an `Unresolved` edge there: neither
    let found = never_fewer_edges(&default, &graph_of(vec![unresolved.clone()]), &walked);
    assert!(none(&found) && !lost(&found), "{found:?}");
    // a record of a method has no such allowance
    record.field = false;
    walked.replaced = vec![record];
    let found = never_fewer_edges(&default, &graph_of(vec![unresolved]), &walked);
    assert!(!none(&found), "{found:?}");
}

#[test]
fn a_digest_that_is_not_zeros_is_written_by_its_first_eight_hex_digits() {
    let (root, g) = line_a();
    let call = index_of(&g, &root, "lineA | each | call each");
    let mut copy = g.clone();
    copy.edges[call].from.digest[..4].copy_from_slice(&[0x01, 0x02, 0x03, 0x04]);
    match &mut copy.edges[call].to {
        typescript_analysis::EdgeTo::Context(id, _) => {
            id.digest[..4].copy_from_slice(&[0x1a, 0x2b, 0x3c, 0x4d]);
        }
        other => panic!("not a call: {other:?}"),
    }
    let mut lines = edges_as_text(&copy, &root);
    let mut plain = edges_as_text(&g, &root);
    let at = lines
        .iter()
        .position(|line| line.contains("@"))
        .expect("a line with a digest");
    assert_eq!(lines[at], "lineA @01020304 | each | call each @1a2b3c4d");
    lines.remove(at);
    plain.remove(call);
    assert_eq!(lines, plain);
}

/// The walk lists the site it emptied (`08-tc4` §0, step 0b). Since D72 that is only a member a complete object lacks (D73, row
/// `props-optional-not-passed`): `Dialog`'s `props.onOpen?.()` when asked at `main`, where the element passes `onClose` and nothing else. No site is listed
/// when the callee is open (`callback-not-passed` asked at `run`), when nothing is passed (the open key: `callback-not-passed` asked at `main`), or when the
/// layer finds functions (`callback-either`).
#[test]
fn the_layer_lists_the_site_it_emptied() {
    let row_of = |id: &str| {
        context_rows()
            .into_iter()
            .find(|row| row.id == id)
            .unwrap_or_else(|| panic!("no row `{id}`"))
    };
    // the positive case: a member that a complete object lacks
    let row = row_of("props-optional-not-passed");
    let (_, project) = open_row(&row);
    let (off, on, walked) = graphs_of(&project, &row, "main");
    let emptied = &walked.emptied;
    let dialog = on
        .defs
        .iter()
        .find(|def| def.qname == "Dialog")
        .expect("a def `Dialog`")
        .id
        .clone();
    // the default graph draws two `Unresolved` edges in `Dialog`; the layer on draws one of them fewer: the site it lacks is the one it emptied
    let unresolved_sites = |graph: &Graph| -> Vec<Site> {
        graph
            .edges
            .iter()
            .filter(|e| e.from.func == dialog && matches!(e.to, EdgeTo::Unresolved(_)))
            .map(|e| e.site)
            .collect()
    };
    let off_sites = unresolved_sites(&off);
    assert_eq!(off_sites.len(), 2, "Dialog's two calls, off: {off_sites:?}");
    let lacking: Vec<Site> = off_sites
        .iter()
        .copied()
        .filter(|site| {
            !on.edges
                .iter()
                .any(|e| e.from.func == dialog && e.site == *site)
        })
        .collect();
    assert_eq!(lacking.len(), 1, "the one site `on` lacks: {lacking:?}");
    assert_eq!(emptied.len(), 1, "{emptied:?}");
    assert_eq!(emptied[0].0, dialog);
    assert_eq!(emptied[0].1, lacking[0]);
    // `props.onClose()` is drawn: the layer calls `close` there
    let close = on
        .defs
        .iter()
        .find(|def| def.qname == "close")
        .expect("a def `close`")
        .id
        .clone();
    assert!(
        on.edges.iter().any(|e| e.from.func == dialog
            && matches!(&e.to, EdgeTo::Context(to, _) if to.func == close)),
        "Dialog calls close with the layer on"
    );
    // the counter follows: said with the layer on, never with it off
    assert_eq!(on.stats.language.get("callee_undefined"), Some(&1));
    assert_eq!(off.stats.language.get("callee_undefined"), None);

    let row = row_of("callback-not-passed");
    let (_, project) = open_row(&row);
    let (off, on, walked) = graphs_of(&project, &row, "main");
    let emptied = &walked.emptied;
    let def_of_run = |graph: &Graph| {
        graph
            .defs
            .iter()
            .find(|def| def.qname == "run")
            .expect("a def `run`")
            .id
            .clone()
    };
    let run = def_of_run(&on);
    {
        let edges: Vec<_> = off.edges.iter().filter(|e| e.from.func == run).collect();
        assert_eq!(edges.len(), 1, "run's only edge in the default graph");
        assert!(matches!(edges[0].to, EdgeTo::Unresolved(_)));
    }
    // since TC4 step 8-2c (D72) a call that passes nothing has the open key: the engine's answer stands, so `main` empties nothing
    assert!(emptied.is_empty(), "{emptied:?}");
    // the open key: the engine's answer stands, nothing is emptied
    let (_, _, walked) = graphs_of(&project, &row, "run");
    assert!(walked.emptied.is_empty(), "{:?}", walked.emptied);
    // the layer finds the functions: nothing is emptied
    let row = row_of("callback-either");
    let (_, project) = open_row(&row);
    let (_, _, walked) = graphs_of(&project, &row, "pick");
    assert!(walked.emptied.is_empty(), "{:?}", walked.emptied);
}

/// The counters follow the edges (`06-tc2` §10, step 5a): a `function_typed_value` is counted only for an edge that is drawn, and the one site whose
/// callee is only `undefined` is counted as `callee_undefined` since it has none.
#[test]
fn the_counters_follow_the_edges() {
    // (row, entry, function_typed_value, callee_undefined) with the layer on; `None` is a counter that is not said at all
    let cases: [(&str, &str, Option<u64>, Option<u64>); 4] = [
        // replaced by the two functions: no unresolved edge is left, so none is counted
        ("callback-either", "pick", None, None),
        // `undefined` alone is the open key since TC4 step 8-2c (D72): the engine's answer stands, counted as before, and no `callee_undefined`
        ("callback-not-passed", "main", Some(1), None),
        // TC3 step 2 reads the write (`cb = cb || fallback`): `handler` and `fallback`, a complete set, so no open entry is left to count
        ("callback-reassigned", "main", None, None),
        // an entry with the open key: the engine's answer stands, counted as before
        ("callback-either", "run", Some(1), None),
    ];
    for (id, entry, function_typed, undefined) in cases {
        let row = context_rows()
            .into_iter()
            .find(|row| row.id == id)
            .unwrap_or_else(|| panic!("no row `{id}`"));
        let (_, project) = open_row(&row);
        let (off, on, _) = graphs_of(&project, &row, entry);
        let said = |graph: &Graph, key: &str| graph.stats.language.get(key).copied();
        assert_eq!(
            said(&on, "function_typed_value"),
            function_typed,
            "{id} {entry}"
        );
        assert_eq!(said(&on, "callee_undefined"), undefined, "{id} {entry}");
        // the split by origin adds up to the total, with the layer on as with it off
        for graph in [&off, &on] {
            let split: u64 = graph
                .stats
                .language
                .iter()
                .filter(|(key, _)| key.starts_with("function_typed_value_"))
                .map(|(_, count)| *count)
                .sum();
            assert_eq!(
                split,
                said(graph, "function_typed_value").unwrap_or(0),
                "{id} {entry}: the split"
            );
        }
        // the layer off counts the open entry wherever the engine gave one, and never says `callee_undefined`
        assert_eq!(said(&off, "callee_undefined"), None, "{id} {entry}");
        assert_eq!(said(&off, "function_typed_value"), Some(1), "{id} {entry}");
    }
}

/// The counters of TC4 step 4 (`policy.md`, the paragraph below the table): said with the layer on, in the rows that name them, and never with it off.
#[test]
fn the_counters_of_the_object_rows() {
    const KEY: &str = "key_slot_objects_two_or_more";
    // (row, entry, the count of the key with the layer on); `None` is a counter that is not said at all
    let cases: [(&str, &str, Option<u64>); 5] = [
        ("object-either", "main", Some(1)),
        ("object-options", "main", None),
        ("object-module-const-exported", "main", None),
        ("object-module-const", "main", None),
        ("props-tag-member", "main", None),
    ];
    for (id, entry, want) in cases {
        let row = context_rows()
            .into_iter()
            .find(|row| row.id == id)
            .unwrap_or_else(|| panic!("no row `{id}`"));
        let (_, project) = open_row(&row);
        let (off, on, _) = graphs_of(&project, &row, entry);
        let said = |graph: &Graph| graph.stats.language.get(KEY).copied();
        assert_eq!(said(&on), want, "{id} {entry}");
        assert_eq!(said(&off), None, "{id} {entry}: the layer is off");
    }
}

/// The counters of TC4 steps 5 and 6 (`policy.md`, the rows marked step 5 or 6), with the layer on and off.
#[test]
fn the_counters_of_the_member_rows() {
    const KEYS: [&str; 2] = [
        "variable_added_to_engine",
        "variable_assigned_more_than_once",
    ];
    // (row, entry, the count of each key with the layer on); `None` is a counter that is not said at all
    let cases: [(&str, &str, [Option<u64>; 2]); 17] = [
        ("object-method", "main", [None, None]),
        ("object-implements", "main", [None, None]),
        ("object-implements", "emit", [None, None]),
        ("props-member-call", "main", [None, None]),
        ("member-named-by-type", "main", [Some(1), None]),
        ("member-named-by-type", "run", [None, None]),
        ("member-named-by-type-instance", "main", [None, None]),
        ("member-two-sources", "main", [Some(1), Some(1)]),
        ("member-nested", "main", [Some(1), None]),
        ("member-field-function", "main", [Some(1), None]),
        ("props-component-as-prop", "main", [None, None]),
        ("props-tag-member", "main", [None, None]),
        ("props-tag-local", "main", [Some(1), None]),
        ("props-spread-through", "main", [None, None]),
        ("props-children", "main", [None, None]),
        ("props-unread-member", "main", [None, None]),
        ("props-tag-named-by-type", "main", [Some(1), None]),
    ];
    for (id, entry, want) in cases {
        let row = context_rows()
            .into_iter()
            .find(|row| row.id == id)
            .unwrap_or_else(|| panic!("no row `{id}`"));
        let (_, project) = open_row(&row);
        let (off, on, _) = graphs_of(&project, &row, entry);
        let said = |graph: &Graph| KEYS.map(|key| graph.stats.language.get(key).copied());
        assert_eq!(said(&on), want, "{id} {entry}");
        assert_eq!(said(&off), [None; 2], "{id} {entry}: the layer is off");
    }
}

/// The counters of TC5 steps 2, 3 and 4a (`policy.md`, the `instance-*` rows), with the layer on and off: `variable_added_to_engine` once per context that draws
/// an instance's method beside the engine's answer, `instance_member_external` once per site whose instance has a library's member, and
/// `instance_dispatch_replaced` once per context that replaces the engine's method by the override the receiver's instances give (it returns before the
/// add-beside rule, so a replaced site says no `variable_added_to_engine`).
#[test]
fn the_counters_of_the_instance_rows() {
    const KEYS: [&str; 3] = [
        "variable_added_to_engine",
        "instance_member_external",
        "instance_dispatch_replaced",
    ];
    // (row, entry, the count of each key with the layer on); `None` is a counter that is not said at all
    let cases: [(&str, &str, [Option<u64>; 3]); 21] = [
        ("instance-interface", "main", [None, None, None]),
        ("instance-interface", "emit", [None, None, None]),
        ("instance-base-class", "main", [None, None, Some(1)]),
        ("instance-not-subclass", "main", [Some(1), None, None]),
        ("instance-two-callers", "main", [None, None, Some(2)]),
        ("instance-inherited", "main", [None, None, None]),
        ("instance-external-base", "main", [None, Some(1), None]),
        (
            "instance-external-member-read",
            "main",
            [None, Some(1), None],
        ),
        ("instance-signature-only", "main", [None, None, None]),
        ("member-named-by-type-instance", "main", [None, None, None]),
        ("instance-replaced-subtree", "main", [None, None, Some(1)]),
        ("instance-open-receiver", "main", [Some(1), None, None]),
        // TC5 step 4a: the `this` of a method called on a receiver
        (
            "instance-this-arrow-property",
            "main",
            [None, None, Some(1)],
        ),
        ("instance-this-dispatch", "main", [None, None, None]),
        ("instance-this-static-receiver", "main", [None, None, None]),
        ("instance-this-not-relevant", "main", [None, None, None]),
        ("instance-literal-this", "main", [None, None, None]),
        // each target's own `this`, and a `this` that is open
        ("instance-this-per-target", "main", [None, None, Some(1)]),
        ("instance-this-open", "main", [Some(1), None, None]),
        // TC5 step 4b: a constructor's `this` and a `this` a nested def captured
        (
            "instance-this-in-constructor",
            "main",
            [None, None, Some(1)],
        ),
        ("instance-this-in-arrow-def", "main", [None, None, Some(1)]),
    ];
    for (id, entry, want) in cases {
        let row = context_rows()
            .into_iter()
            .find(|row| row.id == id)
            .unwrap_or_else(|| panic!("no row `{id}`"));
        let (_, project) = open_row(&row);
        let (off, on, _) = graphs_of(&project, &row, entry);
        let said = |graph: &Graph| KEYS.map(|key| graph.stats.language.get(key).copied());
        assert_eq!(said(&on), want, "{id} {entry}");
        assert_eq!(said(&off), [None; 3], "{id} {entry}: the layer is off");
    }
}

/// TC5 step 4c-3 (D75): `field_replaced` once where the engine's initializer, or a method a field stands over, is left out because the object does not hold it, and
/// where the site is counted so it is not counted as `instance_dispatch_replaced` too; none where the initializer stays (a maybe write, an object literal that holds it,
/// a read that may come first, a field nobody writes, a field read before it is written).
#[test]
fn the_counters_of_the_field_rows() {
    const KEYS: [&str; 2] = ["field_replaced", "instance_dispatch_replaced"];
    let cases: [(&str, Option<u64>); 22] = [
        ("field-engine-named", Some(1)),
        ("field-over-method", Some(1)),
        ("field-named-param", Some(1)),
        ("field-named-open", Some(1)),
        ("field-named-unknown", Some(1)),
        ("field-named-redeclared", Some(1)),
        ("field-named-subclass", Some(1)),
        ("field-named-literal-replaced", Some(1)),
        ("field-named-this", Some(1)),
        ("field-named-read-after", Some(1)),
        ("field-not-subclass-replaced", Some(1)),
        ("field-named-call-result", Some(1)),
        ("field-named-conditional", None),
        ("field-named-literal", None),
        ("field-named-redeclared-early", None),
        ("field-early-use", None),
        ("field-never", None),
        ("field-not-subclass", None),
        ("field-named-partial", Some(1)),
        ("field-named-maybe-partial", Some(1)),
        ("field-own-bind", None),
        ("field-base-unnamed", None),
    ];
    for (id, want) in cases {
        let row = context_rows()
            .into_iter()
            .find(|row| row.id == id)
            .unwrap_or_else(|| panic!("no row `{id}`"));
        let (_, project) = open_row(&row);
        let (off, on, _) = graphs_of(&project, &row, "main");
        let said = |graph: &Graph| KEYS.map(|key| graph.stats.language.get(key).copied());
        assert_eq!(said(&on), [want, None], "{id}");
        assert_eq!(said(&off), [None; 2], "{id}: the layer is off");
    }
}

#[test]
fn value_widened_set_is_counted_where_a_set_passes_the_cap() {
    let mut seen = 0;
    for row in context_rows() {
        let (_, project) = open_row(&row);
        for entry in &row.words[2..] {
            let (off, on, _) = graphs_of(&project, &row, entry);
            let said = |graph: &Graph| graph.stats.language.get("value_widened_set").copied();
            // nine functions through one conditional: the argument is evaluated once, for the one target `run`
            let want = (row.id == "callback-wide" && entry == "pick").then_some(1);
            assert_eq!(said(&on), want, "{} {entry}", row.id);
            assert_eq!(said(&off), None, "{} {entry}: the layer is off", row.id);
            seen += 1;
        }
    }
    assert_eq!(seen, table_entries(), "every entry of every row");
    assert!(seen > 0, "no entry was compared");
}

/// The tripwire (`06-tc2` §10, step 5c): a function drawn at the call of a value that the checker says does not fit the callee's type is counted
/// (`value_type_mismatch`), and inside generic code, where the checker cannot say, `value_type_unchecked`. Every other entry of every row says neither.
#[test]
fn the_tripwire_counts_where_a_function_does_not_fit() {
    let mut seen = 0;
    for row in context_rows() {
        let (_, project) = open_row(&row);
        for entry in &row.words[2..] {
            let (off, on, _) = graphs_of(&project, &row, entry);
            let said = |graph: &Graph, key: &str| graph.stats.language.get(key).copied();
            let here = (row.id.as_str(), entry.as_str());
            // one count for each function that fails, so two where two fail at one site
            let mismatch = match here {
                ("callback-mismatch", "main") => Some(1),
                ("callback-mismatch-two", "main") => Some(2),
                _ => None,
            };
            let unchecked = (here == ("callback-generic", "main")).then_some(2);
            assert_eq!(
                said(&on, "value_type_mismatch"),
                mismatch,
                "{} {entry}",
                row.id
            );
            assert_eq!(
                said(&on, "value_type_unchecked"),
                unchecked,
                "{} {entry}",
                row.id
            );
            for key in ["value_type_mismatch", "value_type_unchecked"] {
                assert_eq!(
                    said(&off, key),
                    None,
                    "{} {entry}: the layer is off",
                    row.id
                );
            }
            if mismatch.is_some() {
                // D61: the mark replaces the open entry. The function is drawn, the site says `value_type_mismatch` once however many functions failed (D61), and the engine's
                // `function_typed_value` does not come back beside the call, so neither the counter nor its split has anything to count
                let split: u64 = on
                    .stats
                    .language
                    .iter()
                    .filter(|(key, _)| key.starts_with("function_typed_value_"))
                    .map(|(_, count)| *count)
                    .sum();
                assert_eq!(said(&on, "function_typed_value"), None);
                assert_eq!(split, 0, "{} {entry}: the split", row.id);
                let marks = on
                    .edges
                    .iter()
                    .filter(|edge| {
                        matches!(&edge.to, EdgeTo::Unresolved(reason) if reason.as_str() == "value_type_mismatch")
                    })
                    .count();
                assert_eq!(marks, 1, "{} {entry}: one mark for the site", row.id);
            }
            seen += 1;
        }
    }
    assert_eq!(seen, table_entries(), "every entry of every row");
    assert!(seen > 0, "no entry was compared");
}

/// The review before TC3, §1.2: the graph of `pick` under a limit on the number of contexts does not depend on what the project was asked before. A file gets
/// its number the first time one of its defs is asked for, so what `touchA` asks first gives `a.ts` its number first; the order of the functions of
/// `flag ? fb : fa` (and so which context a limit cuts) must not follow it.
#[test]
fn the_order_of_requests_does_not_change_a_graph_under_a_limit() {
    let root = tests_dir().join("fixtures/order-under-limit");
    let graph_of = |project: &Project, entry: &'static str, limit: u32| {
        let mut options = precise();
        options.limits = Limits::new(limit, None);
        call_graph(
            project,
            "src/main.ts",
            &Entry::Def {
                qualname: entry,
                occurrence: 0,
            },
            &options,
            &Cancel::new(),
        )
        .unwrap_or_else(|| panic!("no def {entry}"))
    };
    let mut differing = Vec::new();
    for limit in 1..=8 {
        let fresh = Project::open(&root, Path::new("src/main.ts")).unwrap();
        let after = Project::open(&root, Path::new("src/main.ts")).unwrap();
        // `touchA` first: it gives `a.ts` its number before `b.ts`'s
        let _ = graph_of(&after, "touchA", limit);
        let (alone, second) = (
            graph_of(&fresh, "pick", limit),
            graph_of(&after, "pick", limit),
        );
        if alone != second {
            differing.push(limit);
        }
    }
    assert!(
        differing.is_empty(),
        "the graph of `pick` depends on what was asked before it, at limits {differing:?}"
    );
}

/// The cap on the contexts of one function (`cap-per-function`): `run` has three contexts, one for each of `first`, `second` and `third`. At a cap of 2 the third one
/// the breadth-first walk reads is listed, `Incomplete`, counted, and not walked, so `c` is handed over (that edge is `third`'s own) and never called.
#[test]
fn the_cap_per_function_cuts_the_third_context_of_run() {
    let row = context_rows()
        .into_iter()
        .find(|row| row.id == "cap-per-function")
        .expect("the row `cap-per-function`");
    let (_, project) = open_row(&row);
    let graph_and_list_with = |precision: Precision, cap: Option<u32>| {
        let mut options = Options::new(STYLE);
        options.precision = precision;
        options.limits.max_contexts_per_function = cap;
        let entry = Entry::Def {
            qualname: "main",
            occurrence: 0,
        };
        let (graph, walked) =
            call_graph_and_walk(&project, &row.words[1], &entry, &options, &Cancel::new())
                .expect("a def `main`");
        check_invariants(&graph);
        (graph, walked)
    };
    let graph_with = |precision: Precision, cap: Option<u32>| graph_and_list_with(precision, cap).0;
    let off = graph_with(Precision::Default, Some(64));
    let uncapped = graph_with(Precision::Precise, None);
    let (capped, walked) = graph_and_list_with(Precision::Precise, Some(2));
    let qname = |graph: &Graph, id: &typescript_analysis::ContextId| {
        graph.def(&id.func).unwrap().qname.clone()
    };

    // the default graph has one context of `run`, so the cap (64 in `Options::new`) never cut it
    assert!(off.stats.cuts.is_empty(), "{:?}", off.stats.cuts);
    assert!(uncapped.stats.cuts.is_empty(), "{:?}", uncapped.stats.cuts);

    let runs: Vec<_> = capped
        .contexts
        .iter()
        .filter(|c| qname(&capped, &c.id) == "run")
        .collect();
    assert_eq!(runs.len(), 3, "three contexts of `run`");
    let cut: Vec<_> = runs
        .iter()
        .filter(|c| c.status == Status::Incomplete(Cut::MaxContextsPerFunction))
        .collect();
    assert_eq!(cut.len(), 1, "exactly one context of `run` is cut");
    assert!(
        runs.iter()
            .filter(|c| c.status != Status::Incomplete(Cut::MaxContextsPerFunction))
            .all(|c| c.status == Status::Finished)
    );
    assert!(
        capped.edges_from(&cut[0].id).is_empty(),
        "a cut context is not walked"
    );

    // the cut one is the one `third` calls
    let third = capped
        .contexts
        .iter()
        .find(|c| qname(&capped, &c.id) == "third")
        .expect("a context of `third`");
    let third_calls_run: Vec<_> = capped
        .edges_from(&third.id)
        .iter()
        .filter_map(|e| match &e.to {
            EdgeTo::Context(c, _) if qname(&capped, c) == "run" => Some(c.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(third_calls_run, [cut[0].id.clone()]);

    // `c` is handed over by `third` (a passed edge) and no call reaches it: the walk of `run` under `third` would have made it
    let calls_to = |graph: &Graph, name: &str| {
        graph
            .edges
            .iter()
            .filter(|e| !e.passed)
            .filter(|e| matches!(&e.to, EdgeTo::Context(c, _) if qname(graph, c) == name))
            .count()
    };
    assert_eq!(calls_to(&uncapped, "c"), 1, "uncapped, `run` calls `c`");
    assert_eq!(calls_to(&capped, "c"), 0, "capped, nothing calls `c`");
    assert_eq!(calls_to(&capped, "a"), 1);
    assert_eq!(calls_to(&capped, "b"), 1);

    assert_eq!(
        capped.stats.cuts.get(&Cut::MaxContextsPerFunction),
        Some(&1)
    );
    assert_eq!(capped.stats.cuts.len(), 1, "{:?}", capped.stats.cuts);

    assert!(never_fewer_edges(&off, &capped, &walked).is_empty());
    assert!(a_context_is_a_function_of_its_key(&[&uncapped, &capped]).is_empty());

    // a cap of 3 is not reached
    let roomy = graph_with(Precision::Precise, Some(3));
    assert_eq!(roomy, uncapped);
}
