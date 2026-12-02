//! Two properties of graphs made with the context layer (`docs/03-typescript/12-context-layer/03-design.md` §8): `never_fewer_edges` (rules 4 and 5, a pair
//! of graphs, the layer off and on) and `a_context_is_a_function_of_its_key` (a set of graphs). Each returns the problems it found, one sentence each; empty
//! means it holds. They take graphs, so any test can run them on any pair. Rule 7, "off is identical" (the graph with the bit off is the graph without the
//! layer), is not here: it is held by the `-- off` halves of the snapshots and by `the_bit_off_is_the_layer_that_knows_nothing` (`calls/keyed.rs`).

use std::collections::{BTreeMap, BTreeSet};

use typescript_analysis::testing::Walked;
use typescript_analysis::{DefInfo, DefKind, Edge, EdgeTo, Graph, StableDef, Status};

/// A target with the key set aside: what the layer may not change of an answer that is not unresolved.
fn shape(to: &EdgeTo) -> Option<String> {
    match to {
        EdgeTo::Context(id, _) => Some(format!("context {:?}", id.func)),
        EdgeTo::Construct { class, init, .. } => Some(format!(
            "construct {class:?} init {:?}",
            init.as_ref().map(|init| &init.func)
        )),
        EdgeTo::External(external, _) => {
            Some(format!("external {} {}", external.package, external.name))
        }
        EdgeTo::Unresolved(_) => None,
        _ => unreachable!("an edge kind this test does not know"),
    }
}

/// Rules 4 and 5 of `docs/03-typescript/12-context-layer/03-design.md` §8: the layer may replace an unresolved answer, never drop one.
/// (a) every edge of `default` that is not `Unresolved` has an edge in `precise` with the same `from.func`, the same `site`, the same `passed`
///     and the same target with the key set aside (a context: its `func`; a construction: its `class` and its `init`'s `func`; an external: its
///     package and name). One allowance (TC5 step 3, `09-tc5` §4): an edge to a context of `e` at a site that `walked.replaced` lists with `e` among its
///     `engine` defs is allowed to be missing when `precise` has, at that site, an edge to a context of each def of the record's `by`; a record with `field`
///     (TC5 step 4c-3, D75) may have an empty `by`, and then `precise` must have an `Unresolved` edge at that site;
/// (b) every `(from.func, site)` that has an edge in `default` has at least one edge in `precise`, with one allowance (`06-tc2` §10, step 5a; step 0b of
///     `08-tc4` §0): a site whose callee the layer knows to be only `undefined` has none. The walk lists such sites (`walked.emptied`, of the graph `precise`:
///     `typescript_analysis::testing`). A site with no edge in `precise` is allowed only when every edge it had in `default` was `Unresolved` **and**
///     it is in `emptied`; otherwise it is reported;
/// (c) a listed site where `default` has an edge that is not `Unresolved` is reported: the layer emptied a site the engine had an answer for;
/// (d) each record of `walked.replaced` is a replacement and not a loss in disguise: `by` is not empty; each def of `engine` and of `by` is a method (`DefKind::Method`
///     in the defs of `default` or of `precise`) whose qname ends in the same last part; and `default` has, at that site, an edge to a context of each def of
///     `engine`. That `by` overrides `engine` is the code's own check (`walk::replaced`), guarded by the fixture `instance-not-subclass`. A record with `field`
///     (D75) asks of each def of `engine` what it asks above and of `by` no kind and no name; `by` may be empty when `precise` has an `Unresolved` edge at the
///     site, and is reported when it has none. That the removal is right is not checked here: the rows of `field-*` do;
/// (e) a body the layer leaves unreached by a replacement is gone, with what only it calls (transitively): its own edges are not checked; the calls into it are, as replacements.
pub(crate) fn never_fewer_edges(default: &Graph, precise: &Graph, walked: &Walked) -> Vec<String> {
    let name = |graph: &Graph, id: &typescript_analysis::StableDef| {
        graph
            .def(id)
            .map_or_else(|| format!("{id:?}"), |def| def.qname.clone())
    };
    let mut kept: BTreeMap<String, ()> = BTreeMap::new();
    let mut sites: BTreeMap<String, ()> = BTreeMap::new();
    for edge in &precise.edges {
        sites.insert(format!("{:?} {:?}", edge.from.func, edge.site), ());
        if let Some(to) = shape(&edge.to) {
            kept.insert(
                format!("{:?} {:?} {} {to}", edge.from.func, edge.site, edge.passed),
                (),
            );
        }
    }
    let emptied = &walked.emptied;
    let gone = gone(default, precise, walked);
    let listed: BTreeMap<String, ()> = emptied
        .iter()
        .map(|(func, site)| (format!("{func:?} {site:?}"), ()))
        .collect();
    let mut found = Vec::new();
    // the sites of `default` with no edge in `precise`: each with the text to report, and whether every edge it had was unresolved
    let mut lost: BTreeMap<String, (String, bool)> = BTreeMap::new();
    for edge in default
        .edges
        .iter()
        .filter(|edge| !gone.contains(&edge.from.func))
    {
        let at = format!("{:?} {:?}", edge.from.func, edge.site);
        if let Some(to) = shape(&edge.to)
            && !kept.contains_key(&format!("{at} {} {to}", edge.passed))
            && !replaced_away(walked, precise, edge)
        {
            found.push(format!(
                "an edge of `{}` at {:?} ({to}) is not in the graph with the layer on",
                name(default, &edge.from.func),
                edge.site
            ));
        }
        if !sites.contains_key(&at) {
            let entry = lost.entry(at).or_insert_with(|| {
                (
                    format!(
                        "the site {:?} of `{}` has no edge in the graph with the layer on",
                        edge.site,
                        name(default, &edge.from.func)
                    ),
                    true,
                )
            });
            entry.1 &= matches!(edge.to, EdgeTo::Unresolved(_));
        }
    }
    for (at, (report, only_unresolved)) in lost {
        if !(only_unresolved && listed.contains_key(&at)) {
            found.push(report);
        }
    }
    // (d) each replacement, as a record
    for record in &walked.replaced {
        let here = |graph: &Graph, def: &StableDef| {
            graph.edges.iter().any(|edge| {
                edge.from.func == record.func
                    && edge.site == record.site
                    && matches!(&edge.to, EdgeTo::Context(id, _) if id.func == *def)
            })
        };
        let at = format!("{:?} of `{}`", record.site, name(default, &record.func));
        if record.by.is_empty() && !(record.field && unresolved_at(precise, record)) {
            found.push(format!(
                "the replacement at {at} has no def to replace with"
            ));
        }
        let info =
            |def: &StableDef| -> Option<&DefInfo> { default.def(def).or_else(|| precise.def(def)) };
        let last = |def: &StableDef| {
            info(def).map(|info| {
                info.qname
                    .rsplit('.')
                    .next()
                    .unwrap_or(&info.qname)
                    .to_owned()
            })
        };
        let methods: Vec<&StableDef> = if record.field {
            record.engine.iter().collect()
        } else {
            record.engine.iter().chain(&record.by).collect()
        };
        let first = methods.first().and_then(|def| last(def));
        for def in &methods {
            let is_method = info(def).is_some_and(|info| info.kind == DefKind::Method);
            if !is_method || last(def) != first {
                found.push(format!(
                    "the replacement at {at} names `{}`, which is not a method of the same name as the others",
                    info(def).map_or_else(|| format!("{def:?}"), |info| info.qname.clone())
                ));
            }
        }
        for def in &record.engine {
            if !here(default, def) {
                found.push(format!(
                    "the replacement at {at} lists `{}`, which the graph with the layer off does not call there",
                    name(default, def)
                ));
            }
        }
    }
    // (c) each listed site where `default` has an answer
    for (func, site) in emptied {
        let answered = default.edges.iter().any(|edge| {
            edge.from.func == *func
                && edge.site == *site
                && !matches!(edge.to, EdgeTo::Unresolved(_))
        });
        if answered {
            found.push(format!(
                "the layer emptied the site {site:?} of `{}`, where the graph with the layer off has an answer",
                name(default, func)
            ));
        }
    }
    found
}

/// The defs the layer leaves unreached because it replaced every call into them (`09-tc5` §9, step 3 corrected): a def of an `engine` list of `walked.replaced` with no
/// context in `precise`, and then, until nothing changes, any def with no context in `precise`, that is not the def of an entry of `default`, and into which `default`
/// has at least one edge, each of them leaving a def already gone or replaced away. Sorted (rule 9).
fn gone(default: &Graph, precise: &Graph, walked: &Walked) -> BTreeSet<StableDef> {
    let has_context = |def: &StableDef| {
        precise
            .contexts
            .iter()
            .any(|context| context.id.func == *def)
    };
    let mut gone: BTreeSet<StableDef> = walked
        .replaced
        .iter()
        .flat_map(|record| &record.engine)
        .filter(|def| !has_context(def))
        .cloned()
        .collect();
    loop {
        let mut added = Vec::new();
        for context in &default.contexts {
            let def = &context.id.func;
            if gone.contains(def)
                || added.contains(def)
                || has_context(def)
                || default.entries.iter().any(|entry| entry.func() == def)
            {
                continue;
            }
            let into: Vec<&Edge> = default
                .edges
                .iter()
                .filter(|edge| matches!(&edge.to, EdgeTo::Context(id, _) if id.func == *def))
                .collect();
            // a def nothing calls is not reached by a replacement: only an entry is reached so
            if !into.is_empty()
                && into.iter().all(|edge| {
                    gone.contains(&edge.from.func) || replaced_away(walked, precise, edge)
                })
            {
                added.push(def.clone());
            }
        }
        if added.is_empty() {
            return gone;
        }
        gone.extend(added);
    }
}

/// Whether `edge`, an edge of the graph with the layer off, is one the layer replaced on purpose (TC5 step 3): the walk lists its site with the def of its target among the
/// engine's, and `precise` has at that site an edge to a context of each def the record puts in its place.
fn replaced_away(walked: &Walked, precise: &Graph, edge: &Edge) -> bool {
    let EdgeTo::Context(target, _) = &edge.to else {
        return false;
    };
    walked.replaced.iter().any(|record| {
        record.func == edge.from.func
            && record.site == edge.site
            && record.engine.contains(&target.func)
            && (!record.by.is_empty() || unresolved_at(precise, record))
            && record.by.iter().all(|by| {
                precise.edges.iter().any(|other| {
                    other.from.func == record.func
                        && other.site == record.site
                        && matches!(&other.to, EdgeTo::Context(id, _) if id.func == *by)
                })
            })
    })
}

/// Whether `precise` has an `Unresolved` edge at the site of `record`: what a replacement that names no function leaves (`Replaced::by` empty).
fn unresolved_at(precise: &Graph, record: &typescript_analysis::testing::Replaced) -> bool {
    precise.edges.iter().any(|edge| {
        edge.from.func == record.func
            && edge.site == record.site
            && matches!(edge.to, EdgeTo::Unresolved(_))
    })
}

/// A context is a function of its key: a context id that is `Status::Finished` in two or more of `graphs` has the same edges leaving it in
/// each (compared as the sorted `format!("{:?} {} {:?}", edge.site, edge.passed, edge.to)` of the edges whose `from` is that id).
pub(crate) fn a_context_is_a_function_of_its_key(graphs: &[&Graph]) -> Vec<String> {
    // the context's id, then for each graph that finished it: the graph's place and the sorted edges that leave it
    type Seen = Vec<(usize, Vec<String>)>;
    let mut by_context: BTreeMap<String, (String, Seen)> = BTreeMap::new();
    for (place, graph) in graphs.iter().enumerate() {
        for context in graph
            .contexts
            .iter()
            .filter(|context| matches!(context.status, Status::Finished))
        {
            let mut edges: Vec<String> = graph
                .edges
                .iter()
                .filter(|edge| edge.from == context.id)
                .map(|edge| format!("{:?} {} {:?}", edge.site, edge.passed, edge.to))
                .collect();
            edges.sort();
            let shown = graph
                .def(&context.id.func)
                .map_or_else(|| format!("{:?}", context.id.func), |def| def.qname.clone());
            by_context
                .entry(format!("{:?}", context.id))
                .or_insert_with(|| (shown, Vec::new()))
                .1
                .push((place, edges));
        }
    }
    by_context
        .into_values()
        .filter_map(|(shown, seen)| {
            let (first, edges) = seen.first()?;
            let other = seen.iter().find(|(_, other)| other != edges)?;
            Some(format!(
                "the context of `{shown}` has different edges in graph {first} and in graph {}",
                other.0
            ))
        })
        .collect()
}
