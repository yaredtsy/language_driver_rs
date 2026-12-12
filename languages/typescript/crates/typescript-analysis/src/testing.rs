//! Not API. What a graph's walk knew that the graph does not say: the sites the layer emptied (a callee that holds only `undefined` has no edge), and the
//! sites where it replaced the engine's answer (TC5 step 3). The crate's own tests read it to make "never fewer edges" exact (`tests/common/context.rs`,
//! `08-tc4` §0, step 0b; `09-tc5` §9); the public call functions still return a `Graph` and nothing else (rule 7). Turned on by the feature `__testing`,
//! which the crate's tests enable through a dev-dependency on itself.

use analyzer_core::graph::{Entry, Graph, Site, StableDef};
use analyzer_core::solve::{Budget, Cancel};

use crate::calls::graph_and_walk;
use crate::{Options, Project, Session};

/// What the walk of one graph knew that the graph does not say.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Walked {
    /// The sites the layer emptied: a callee that holds only `undefined` has no edge. Sorted, without repeats.
    pub emptied: Vec<(StableDef, Site)>,
    /// The sites where the layer replaced the engine's answer, sorted, without repeats.
    pub replaced: Vec<Replaced>,
    /// What the solver's stack and groups did for this graph (`09-return-values` §6 `[measure]`): not in `Stats`, so no graph moves.
    pub solve: analyzer_core::solve::SolveReport,
    /// For each ask that walked a context: the read of the asking walk that caused it (`callee`, `key`, `returned`, `variable row`, `other`) and whether the
    /// context's final value holds a function, a class, an object or an instance; how many (`09-return-values` §11.2, step 5c measure).
    pub asks: std::collections::BTreeMap<(String, bool), u64>,
}

/// One site where the layer took the engine's methods away for the override the receiver's instances give (`09-tc5` §4).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Replaced {
    /// The def whose body holds the site.
    pub func: StableDef,
    /// The site, relative to the start of `func`.
    pub site: Site,
    /// The engine's defs there, sorted.
    pub engine: Vec<StableDef>,
    /// The defs that stand for them, sorted: each is one of `engine` or overrides one. With `field`, any functions, and none when the layer could not name one (the
    /// site then has an `Unresolved` edge).
    pub by: Vec<StableDef>,
    /// The engine's def is a field's initializer, or a method a field stands over, that the object does not hold: the class's constructors replaced it (D75).
    pub field: bool,
}

/// `call_graph`, and what its walk knew.
pub fn call_graph_and_walk(
    project: &Project,
    file: &str,
    entry: &Entry<'_>,
    opts: &Options,
    cancel: &Cancel,
) -> Option<(Graph, Walked)> {
    graph_and_walk(project, file, entry, opts, &Budget::default(), cancel)
}

/// `Session::graph`, and what its walk knew.
pub fn session_graph_and_walk(
    session: &Session,
    file: &str,
    entry: &Entry<'_>,
    budget: &Budget,
    cancel: &Cancel,
) -> Option<(Graph, Walked)> {
    graph_and_walk(
        session.project()?,
        file,
        entry,
        session.options(),
        budget,
        cancel,
    )
}
