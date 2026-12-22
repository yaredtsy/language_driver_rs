//! The call graph: `TypeScript` is the language the core's flat solver walks, and `call_graph` is the one public function that runs it.
//!
//! One context per function **and key** (`Lang::Key`): the solver walks each `(function, key)` once. The key is the layer's when `Precision::Precise`
//! (`walk::key_of`, the only place that makes one: each call into project code passes the key its arguments, and the variables a nested function captures,
//! make, with the parameters that cannot reach a call left out) and the open key `KeyId::OPEN` (digest zeros) otherwise. With the layer on, it reads each walked
//! body's table (`Lang::walk`) and asks `eval` about each callee that the engine could only call "a function-typed value"; where the key says which functions
//! that is, the site draws a call to each (`walk::resolve_from_env`), and every other edge is the engine's.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use analyzer_core::edit::MarkerStyle;
use analyzer_core::graph::{Basis, DefInfo, EdgeTo, Entry, Graph, Site, StableDef};
use analyzer_core::outline::DefKind;
use analyzer_core::solve::{Ask, Budget, Cancel, Lang, Limits, Solver, Start, Summary};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::Project;
use crate::caps::Caps;
use crate::env::{Env, VARIABLE_WRITE_UNMODELLED};
use crate::eval::{CallTarget, World, anon_kinds, eval, for_key, join};
use crate::flow::{DefId, Expr, FieldFunctions, Flow, MemberOf, Returns, Slot, VarId};
use crate::key::{CanonVar, Key, KeyData, KeyId, Keys};
use crate::needs::{Reads, needs_of_component};
use crate::nested::{CaptureList, Nested, ObjectData};
use crate::relevance::relevant;
use crate::sem::{
    Fits, Func, FunctionOrigin, HandOvers, Handed, Resolved, Sem, SiteFacts, UNHANDLED_KEY,
    Uncovered, counted,
};
#[cfg(feature = "__testing")]
use crate::testing::Replaced;
use crate::trust::{Trust, trust_of_component};
use crate::value::VALUE_WIDENED_SET;
use crate::value::{Captures, ObjectId, One, Value};
use crate::walk::{self, Walking};

/// The key of the counter in `Stats.language` for a key that named a def or a variable the program does not know: it is the open key then (`intern_key`). It
/// should never be counted; a number above 0 is a bug to look for.
pub(crate) const KEY_NAMES_UNKNOWN_DEF: &str = "key_names_unknown_def";
/// A slot of a key (a parameter, or a captured variable) whose value holds two or more objects, counted once for each, each time a key is made (`intern_key`).
/// The objects counted are the reduced ones (`eval::for_key`): objects that differ only in data are one object by then and are not counted.
/// Only objects at the top of the value are counted, not those inside another object: an upper bound for `08-tc4` §10 row 10, read at step 8.
pub(crate) const KEY_SLOT_OBJECTS_TWO_OR_MORE: &str = "key_slot_objects_two_or_more";

/// How to build a graph. The marker style is how a def's marker is read (`ID: …` in its JSDoc).
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Options {
    /// The cost limits of the request: core's defaults and the cap on contexts per function ([`CONTEXTS_PER_FUNCTION`]). With `Precision::Default` a function has
    /// one context, so the cap never cuts there.
    pub limits: Limits,
    pub marker: MarkerStyle<'static>,
    /// Whether the context layer is on. `Precision::Precise` unless set (D64).
    pub precision: Precision,
}

/// How much the analyzer may know about the values a function is given (`docs/03-typescript/12-context-layer/`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Precision {
    /// The engine's resolver alone: what every release before the first tag with the layer gave (D64).
    Default,
    /// The context layer on, and what a caller gets when it names no precision (D64). It reads each walked body's table, splits contexts by the functions a call passes, and where an engine answer is a function-typed value the key resolves, draws a call to each function. A graph has no fewer edges than `Default`'s, bar the sites a callee that is only `undefined` empties.
    #[default]
    Precise,
}

impl Precision {
    /// The layer this asks for: `None` is off (no table is read), a set is on with those bits, **even an empty one**.
    pub(crate) fn layer(self) -> Option<Caps> {
        match self {
            Precision::Default => None,
            Precision::Precise => {
                let caps = Caps::BUILT;
                #[cfg(feature = "__testing")]
                let caps = probed(caps);
                Some(caps)
            }
        }
    }
}

/// The probes of the measures, only in a build with `__testing`: `TS_PROBE_FILES=1` adds `Caps::FILES` (step 6, off by default, D93), and
/// `TS_PROBE_NO_RETURNS=1` takes `Caps::RETURNS` away (TC5's layer). With both set the layer is TC5's: `FILES` does nothing without `RETURNS`
/// (`TypeScript::asks_files`).
#[cfg(feature = "__testing")]
fn probed(mut caps: Caps) -> Caps {
    if std::env::var_os("TS_PROBE_FILES").is_some() {
        caps |= Caps::FILES;
    }
    if std::env::var_os("TS_PROBE_NO_RETURNS").is_some() {
        caps -= Caps::RETURNS;
    }
    caps
}

/// The cap on contexts per function (`docs/03-typescript/12-context-layer/03-design.md` §12): Python's `contexts_per_func`.
pub(crate) const CONTEXTS_PER_FUNCTION: u32 = 64;

/// The cost limits of a request: core's defaults, and the cap on contexts per function.
pub(crate) fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_contexts_per_function = Some(CONTEXTS_PER_FUNCTION);
    limits
}

impl Options {
    /// The default cost limits with the cap on contexts per function (it never cuts under `Precision::Default`, where a function has one context), the
    /// default precision (`Precision::Precise`, D64), and `marker` for reading markers.
    pub fn new(marker: MarkerStyle<'static>) -> Self {
        Options {
            limits: limits(),
            marker,
            precision: Precision::default(),
        }
    }
}

/// The language the solver walks: one program, read through `Sem`.
pub(crate) struct TypeScript<'p> {
    pub(crate) sem: &'p Sem,
    pub(crate) style: MarkerStyle<'p>,
    /// Counters that are not the reason of an edge (`walk::INHERITED_*`), put in `Stats.language` by `call_graph`. What a **walk** counts is not written here
    /// by the walk: it travels in its summary (`Counts`) and `Lang::count` adds it, once, when its context is drawn (`09-return-values` §5.1). Written directly
    /// only outside any walk (`start_of`, `call_graph`).
    notes: RefCell<BTreeMap<&'static str, u64>>,
    /// The counts of the walks running now, innermost last: each `Lang::walk` pushes its own and pops it into its summary, so a nested walk (a value asked for
    /// by `ask`) never writes into its asker's. Empty outside any walk, where a note goes straight to `notes`.
    walking: RefCell<Vec<Counts<'p>>>,
    /// The defs whose body a **drawn** context has counted in this request (`TypeScript` is made per request), read and written only by `count`. With the layer
    /// on one def is walked once for each of its keys; what the body *has* is counted by the first context drawn only (`note_body`).
    defs_walked: RefCell<FxHashSet<DefId>>,
    /// The defs the drawn contexts' bodies hand over, by identity, and whether each was written inside an expression (`Sem::handed_over`). Compared with the
    /// graph's edges by `call_graph`, once they are known. Written by `count`.
    handed: RefCell<HashMap<StableDef, bool>>,
    /// The ids of the defs described that have a marker another def of their file owns (D34). Described more than once, so a set; `finish` counts the ones the
    /// graph holds.
    demoted: RefCell<FxHashSet<StableDef>>,
    /// The sites a drawn context of this request left with no edge because the callee holds only `undefined` (`walk::resolve_from_env`), for the tests' "never
    /// fewer edges" (`08-tc4` §0, step 0b). Written by `count`.
    emptied: RefCell<Vec<(Func<'p>, Site)>>,
    /// The sites a drawn context of this request replaced the engine's answer at (`walk::replaced`, TC5 step 3): the def, the site, the engine's defs, and the
    /// defs that stand for them; for the tests' "never fewer edges". Written by `count`.
    replaced: RefCell<Vec<ReplacedSite<'p>>>,
    /// Every key of this request (`key.rs`); `digest` reads it, and the walk interns into it (`intern_key`).
    keys: RefCell<Keys>,
    /// Every list of captured variables of this request (`nested.rs`): a `One::Closure` is a number into it.
    nested: RefCell<Nested>,
    /// The env of each file's own code that a variable of it was asked of (`World::module_value`): made once per request, under the open key, and solved once.
    /// Used unless files are asked (`asks_files`, off by default, D93). Looked up, never iterated (rule 9). An `Rc`, so the map's borrow is released before the
    /// env is evaluated.
    modules: RefCell<FxHashMap<DefId, Rc<Env>>>,
    /// What the engine said of each site of each def (`TypeScript::callee_with_facts`), kept for the request when the layer runs: a fact of the program, asked
    /// again at every context of the same def. Looked up, never iterated (rule 9).
    callees: RefCell<FxHashMap<(DefId, usize), Rc<Answer<'p>>>>,
    /// Whether a function fits the type of a site's callee (`TypeScript::fits`), kept the same way.
    fitted: RefCell<FxHashMap<(DefId, usize, DefId), Fits>>,
    /// What each def hands over (`TypeScript::handed_over`), kept the same way.
    handed_over: RefCell<FxHashMap<DefId, Rc<HandOvers<'p>>>>,
    /// Whether the context layer runs, and with which bits (`Precision::layer`). `None`: no table is read and no `Env` is built.
    layer: Option<Caps>,
    /// `Sem::checker_busy` when this request began: the handles refused since are this request's (`finish` counts them as `checker_refused`).
    checker_busy_at_start: u64,
    /// Every `(func, key)` `Lang::walk` was asked for, in order: `calls/keyed.rs` walks each again alone.
    #[cfg(test)]
    walked: RefCell<Vec<(Func<'p>, KeyId)>>,
    /// What `measure_contexts` (`calls/keyed.rs`) asks of a solve: whether `key_of` masks the parameters a callee never reads, and every key data it made.
    #[cfg(test)]
    measure: RefCell<keyed::Measure>,
}

/// What the engine says a site calls, and the facts found with it (`Sem::callee_with_facts`).
type Answer<'p> = (Vec<Resolved<'p>>, SiteFacts);

/// A site a walk replaced the engine's answer at: the def, the site, the engine's defs, the defs that stand for them, and whether the engine's def is a class
/// field's initializer, or a method a field stands over (`TypeScript::note_replaced`).
type ReplacedSite<'p> = (Func<'p>, Site, Vec<Func<'p>>, Vec<Func<'p>>, bool);

/// What one walk counted (`09-return-values` §5.1): built while the walk runs, returned in its summary, and added to the language once, by `Lang::count`, when
/// the context is drawn. A walk that is thrown away (an earlier round of a group, a parked walk that merged) counted nothing, and neither did a context walked
/// only for its value.
///
/// > 🦀 Why a plain value and not a write into the language: a context can be walked several times, and only the last walk's summary is the answer. If each
/// > walk wrote into the language's counters as it ran, the earlier walks' counts would stay. Here a walk only fills its own `Counts`; whoever keeps the
/// > summary decides whether to add it.
pub(crate) struct Counts<'p> {
    /// The def the walk was of: `count` adds the body notes only for the first context drawn of each def.
    def: Option<DefId>,
    /// What this context did (`note_walk`): added by every context drawn.
    walk: BTreeMap<&'static str, u64>,
    /// What the body has (`note_body`): the same in every context of the def, so added by the def's first context drawn only.
    body: BTreeMap<&'static str, u64>,
    /// The defs the body hands over (`note_handed_over`), by identity, and whether each was written inside an expression.
    handed: Vec<(StableDef, bool)>,
    /// `note_emptied`, in the order the walk met them.
    emptied: Vec<(Func<'p>, Site)>,
    /// `note_replaced`, in the order the walk met them.
    replaced: Vec<ReplacedSite<'p>>,
}

impl Counts<'_> {
    /// Nothing counted, of no def: what `walk::body` puts in a summary before `Lang::walk` replaces it with the walk's own.
    pub(crate) fn none() -> Self {
        Counts {
            def: None,
            walk: BTreeMap::new(),
            body: BTreeMap::new(),
            handed: Vec::new(),
            emptied: Vec::new(),
            replaced: Vec::new(),
        }
    }
}

/// `n` more of `key`; nothing when `n` is 0, so a key is in a map only when there is something to say.
fn add_to(map: &mut BTreeMap<&'static str, u64>, key: &'static str, n: u64) {
    if n > 0 {
        *map.entry(key).or_default() += n;
    }
}

impl<'p> TypeScript<'p> {
    pub(crate) fn new(sem: &'p Sem, style: MarkerStyle<'p>) -> Self {
        TypeScript {
            sem,
            style,
            notes: RefCell::new(BTreeMap::new()),
            walking: RefCell::new(Vec::new()),
            defs_walked: RefCell::default(),
            handed: RefCell::new(HashMap::new()),
            demoted: RefCell::default(),
            emptied: RefCell::new(Vec::new()),
            replaced: RefCell::new(Vec::new()),
            keys: RefCell::new(Keys::new()),
            nested: RefCell::new(Nested::new()),
            modules: RefCell::default(),
            callees: RefCell::default(),
            fitted: RefCell::default(),
            handed_over: RefCell::default(),
            layer: None,
            checker_busy_at_start: sem.checker_busy(),
            #[cfg(test)]
            walked: RefCell::new(Vec::new()),
            #[cfg(test)]
            measure: RefCell::default(),
        }
    }

    /// What the engine says the site at `site_index` of `f` calls, and what else is known of the site (`Sem::callee_with_facts`). A fact of the program, asked
    /// again at every context of the same def: kept for the request when the layer runs, and not kept with it off (a def is walked once there). Every counter
    /// the walk notes from it is noted at each call, from the kept answer.
    pub(crate) fn callee_with_facts(&self, f: Func<'p>, site_index: usize) -> Rc<Answer<'p>> {
        if self.layer.is_none() {
            return Rc::new(self.sem.callee_with_facts(f, site_index, self.style));
        }
        let key = (self.sem.def_id(f), site_index);
        if let Some(kept) = self.callees.borrow().get(&key) {
            return Rc::clone(kept);
        }
        let made = Rc::new(self.sem.callee_with_facts(f, site_index, self.style));
        self.callees.borrow_mut().insert(key, Rc::clone(&made));
        made
    }

    /// Whether `target` fits the type of the callee at `site_index` of `f` (`Sem::fits`). A fact of the program, asked again at every context of the same def:
    /// kept for the request when the layer runs, and not kept with it off.
    pub(crate) fn fits(&self, f: Func<'p>, site_index: usize, target: Func<'p>) -> Fits {
        if self.layer.is_none() {
            return self.sem.fits(f, site_index, target, self.style);
        }
        let key = (self.sem.def_id(f), site_index, self.sem.def_id(target));
        if let Some(&kept) = self.fitted.borrow().get(&key) {
            return kept;
        }
        let made = self.sem.fits(f, site_index, target, self.style);
        self.fitted.borrow_mut().insert(key, made);
        made
    }

    /// What `f`'s body hands over (`Sem::handed_over`). A fact of the program, asked again at every context of the same def: kept for the request when the
    /// layer runs; with it off the answer is wrapped and not kept.
    pub(crate) fn handed_over(&self, f: Func<'p>) -> Rc<HandOvers<'p>> {
        if self.layer.is_none() {
            return Rc::new(self.sem.handed_over(f, self.style));
        }
        let key = self.sem.def_id(f);
        if let Some(kept) = self.handed_over.borrow().get(&key) {
            return Rc::clone(kept);
        }
        let made = Rc::new(self.sem.handed_over(f, self.style));
        self.handed_over.borrow_mut().insert(key, Rc::clone(&made));
        made
    }

    /// Whether the context layer runs with all of `caps`.
    pub(crate) fn knows(&self, caps: Caps) -> bool {
        self.layer.is_some_and(|layer| layer.contains(caps))
    }

    /// Whether a file's context is asked for the values of its variables (TC6 step 6): the layer knows `RETURNS` and `FILES`. `FILES` is off by default (D93),
    /// and then a variable of a file is read from the env this language keeps for the request (`modules`). Everything that depends on it asks here.
    pub(crate) fn asks_files(&self) -> bool {
        self.knows(Caps::RETURNS | Caps::FILES)
    }

    /// The number of the key that holds `data`, interned in this request's `Keys`. A def in it is named by the id the graph gives it. A key that names a def
    /// or a variable this program does not know is the open key, and `key_names_unknown_def` is counted: an analysis step never fails (`CLAUDE.md` rule 8).
    ///
    /// A key keeps only what can reach a call (`for_key`, TC4 step 4c): every object in a slot or a captured value is reduced first, before anything reads
    /// `data`, so `KEY_SLOT_OBJECTS_TWO_OR_MORE` counts reduced objects and the digest is of the reduced key.
    pub(crate) fn intern_key(&self, mut data: KeyData) -> KeyId {
        let world: &dyn World = self;
        for value in data.params.iter_mut() {
            *value = for_key(world, &anon_kinds(world, value));
        }
        data.this = for_key(world, &anon_kinds(world, &data.this));
        for (_, value) in data.captured.iter_mut() {
            *value = for_key(world, &anon_kinds(world, value));
        }
        if !self.names_are_known(&data) {
            self.note_walk(KEY_NAMES_UNKNOWN_DEF);
            return KeyId::OPEN;
        }
        let two_or_more = |value: &Value| {
            value
                .known()
                .iter()
                .filter(|one| matches!(one, One::Object(_)))
                .count()
                >= 2
        };
        for value in data
            .params
            .iter()
            .chain(data.captured.iter().map(|(_, value)| value))
        {
            if two_or_more(value) {
                self.note_walk(KEY_SLOT_OBJECTS_TWO_OR_MORE);
            }
        }
        // `names_are_known` has said every def is known, so the placeholder is never written into a digest
        let unknown = || StableDef::Path {
            module: String::new(),
            qname: String::new(),
            nth: 0,
        };
        let stable = |def: DefId| {
            self.sem
                .func(def)
                .map_or_else(unknown, |func| self.sem.describe(func, self.style).id)
        };
        let stable_var = |var: VarId| {
            // the `this` of a def (TC5 step 4b): no variable can be named `this`
            if var.is_this() {
                return CanonVar {
                    def: stable(var.def),
                    name: "this".into(),
                    nth: 0,
                };
            }
            let (name, nth) = self.sem.var_name(var, self.style).unwrap_or_default();
            CanonVar {
                def: stable(var.def),
                name,
                nth,
            }
        };
        let list = |captures: Captures| World::captured(self, captures);
        let objects = |id: ObjectId| World::object_data(self, id);
        self.keys
            .borrow_mut()
            .intern(data, stable, stable_var, list, objects)
    }

    /// The JSON of the canonical form of `key`, the bytes its digest is made from, with the names `intern_key` gives (tests and measures only).
    #[cfg(test)]
    pub(crate) fn key_json(&self, key: KeyId) -> String {
        let unknown = || StableDef::Path {
            module: String::new(),
            qname: String::new(),
            nth: 0,
        };
        let stable = |def: DefId| {
            self.sem
                .func(def)
                .map_or_else(unknown, |func| self.sem.describe(func, self.style).id)
        };
        let stable_var = |var: VarId| {
            // the `this` of a def (TC5 step 4b): no variable can be named `this`
            if var.is_this() {
                return CanonVar {
                    def: stable(var.def),
                    name: "this".into(),
                    nth: 0,
                };
            }
            let (name, nth) = self.sem.var_name(var, self.style).unwrap_or_default();
            CanonVar {
                def: stable(var.def),
                name,
                nth,
            }
        };
        let list = |captures: Captures| World::captured(self, captures);
        let objects = |id: ObjectId| World::object_data(self, id);
        self.keys
            .borrow()
            .json_of(key, stable, stable_var, list, objects)
    }

    /// Whether every def `data` names is one of this program: the defs of its values (a closure's own def, not the lists it holds, and not what an object holds:
    /// they were made from this program's values, and walking them again on every key would copy each list), and the def of each variable it captured.
    fn names_are_known(&self, data: &KeyData) -> bool {
        let known = |def: DefId| self.sem.func(def).is_some();
        let value_is_known = |value: &Value| {
            value.known().iter().all(|one| match one {
                One::Fn(def)
                | One::Anon(def, _)
                | One::Closure(def, _)
                | One::Class(def)
                | One::Instance(def) => known(*def),
                One::AnonArrow | One::AnonFunction | One::Undefined | One::Object(_) => true,
            })
        };
        data.params.iter().all(value_is_known)
            && value_is_known(&data.this)
            && data
                .captured
                .iter()
                .all(|(var, value)| known(var.def) && value_is_known(value))
    }

    /// The same, with the context layer as `layer` says.
    pub(crate) fn with_layer(mut self, layer: Option<Caps>) -> Self {
        self.layer = layer;
        self
    }

    /// Count what a walked body hands over or calls that no edge covers (`Uncovered`), once per occurrence. A count and nothing else: no edge, no node. A fact
    /// of the body, so a body note (`note_body`).
    pub(crate) fn note_uncovered(&self, uncovered: &[Uncovered]) {
        for kind in uncovered {
            self.note_body(kind.counter());
        }
    }

    /// Remember the functions a walked body hands over (`Sem::handed_over`). A function written inside an expression and also named is counted once, as
    /// written. A name has an edge (D22), so a def named is reached and is not counted: what is left is the def written inside an expression, until it has
    /// an edge too.
    pub(crate) fn note_handed_over(&self, handed: &[Handed<'p>]) {
        let made: Vec<(StableDef, bool)> = handed
            .iter()
            .map(|held| (self.sem.describe(held.func, self.style).id, held.written))
            .collect();
        match self.walking.borrow_mut().last_mut() {
            Some(counts) => counts.handed.extend(made),
            None => Self::merge_handed(&mut self.handed.borrow_mut(), made),
        }
    }

    fn merge_handed(known: &mut HashMap<StableDef, bool>, made: Vec<(StableDef, bool)>) {
        for (id, written) in made {
            *known.entry(id).or_insert(false) |= written;
        }
    }

    /// Remember that the walk of `f` left `site` with no edge because its callee holds only `undefined` (`walk::resolve_from_env`).
    pub(crate) fn note_emptied(&self, f: Func<'p>, site: Site) {
        match self.walking.borrow_mut().last_mut() {
            Some(counts) => counts.emptied.push((f, site)),
            None => self.emptied.borrow_mut().push((f, site)),
        }
    }

    /// Remember that the walk of `f` replaced the engine's defs `engine` at `site` by `by` (`walk::replaced`, `walk::field_replaced`); `field` when a class field's
    /// initializer, or a method a field stands over, is what the object does not hold (D75).
    pub(crate) fn note_replaced(
        &self,
        f: Func<'p>,
        site: Site,
        engine: &[Func<'p>],
        by: &[Func<'p>],
        field: bool,
    ) {
        let made = (f, site, engine.to_vec(), by.to_vec(), field);
        match self.walking.borrow_mut().last_mut() {
            Some(counts) => counts.replaced.push(made),
            None => self.replaced.borrow_mut().push(made),
        }
    }

    /// Every `(func, key)` `Lang::walk` was asked for so far, in order.
    #[cfg(test)]
    pub(crate) fn walked(&self) -> Vec<(Func<'p>, KeyId)> {
        self.walked.borrow().clone()
    }

    /// The sites `note_emptied` was told, each def as the id the graph's edges carry, sorted and without repeats (one def walked in two contexts can empty
    /// the same site twice).
    #[cfg(feature = "__testing")]
    pub(crate) fn emptied_sites(&self) -> Vec<(StableDef, Site)> {
        let mut sites: Vec<(StableDef, Site)> = self
            .emptied
            .borrow()
            .iter()
            .map(|(f, site)| (self.sem.describe(*f, self.style).id, *site))
            .collect();
        sites.sort();
        sites.dedup();
        sites
    }

    /// The sites `note_replaced` was told, each def as the id the graph's edges carry, each list sorted, the whole sorted and without repeats (one def walked
    /// in two contexts replaces the same site twice).
    #[cfg(feature = "__testing")]
    pub(crate) fn replaced_sites(&self) -> Vec<Replaced> {
        let id = |func: &Func<'p>| self.sem.describe(*func, self.style).id;
        let ids = |funcs: &[Func<'p>]| {
            let mut ids: Vec<StableDef> = funcs.iter().map(id).collect();
            ids.sort();
            ids.dedup();
            ids
        };
        let mut sites: Vec<Replaced> = self
            .replaced
            .borrow()
            .iter()
            .map(|(f, site, engine, by, field)| Replaced {
                func: id(f),
                site: *site,
                engine: ids(engine),
                by: ids(by),
                field: *field,
            })
            .collect();
        sites.sort_by(|a, b| {
            (&a.func, a.site, &a.engine, &a.by, a.field)
                .cmp(&(&b.func, b.site, &b.engine, &b.by, b.field))
        });
        sites.dedup();
        sites
    }

    /// Count one more of `key`, a fact of **what the body has**: the same in every context of the def, so it is counted by the def's first walk in this request
    /// and dropped in a later one (`06-tc2` §6, step 6). Outside any walk it counts.
    pub(crate) fn note_body(&self, key: &'static str) {
        self.note_body_n(key, 1);
    }

    /// `n` more of `key`, as `note_body`; nothing when `n` is 0, so the key is in `Stats.language` only when there is something to say.
    pub(crate) fn note_body_n(&self, key: &'static str, n: u64) {
        match self.walking.borrow_mut().last_mut() {
            // kept with the walk: `count` adds it only for the def's first context drawn
            Some(counts) => add_to(&mut counts.body, key, n),
            // outside a walk it counts
            None => add_to(&mut self.notes.borrow_mut(), key, n),
        }
    }

    /// Count one more of `key`, a fact of **what this context did** (the tripwire, `callee_undefined`, the split of `function_typed_value`): one for each
    /// walk, since each walk of a def is its own context and draws its own edges.
    pub(crate) fn note_walk(&self, key: &'static str) {
        self.note_walk_n(key, 1);
    }

    /// Counts go into a throwaway `Counts` from here to `walking_pop_scratch`: a resolution made in the middle of `eval::solve` is not the final one, and
    /// what it counts is not the walk's to say.
    /// How many walks' counts are on the stack: 1 inside the breadth-first loop's own walk, more inside a walk made for a value (`walk::Walking::top`).
    pub(crate) fn walking_depth(&self) -> usize {
        self.walking.borrow().len()
    }

    pub(crate) fn walking_push_scratch(&self) {
        self.walking.borrow_mut().push(Counts::none());
    }

    pub(crate) fn walking_pop_scratch(&self) {
        self.walking.borrow_mut().pop();
    }

    /// `n` more of `key`, as `note_walk`; nothing when `n` is 0.
    pub(crate) fn note_walk_n(&self, key: &'static str, n: u64) {
        match self.walking.borrow_mut().last_mut() {
            Some(counts) => add_to(&mut counts.walk, key, n),
            None => add_to(&mut self.notes.borrow_mut(), key, n),
        }
    }
}

impl World for TypeScript<'_> {
    fn flow(&self, def: DefId) -> Option<Arc<Flow>> {
        self.sem.flow(def, self.style)
    }

    fn around(&self, def: DefId) -> Option<DefId> {
        self.sem.around_of(def, self.style)
    }

    fn widened(&self) {
        self.note_walk(VALUE_WIDENED_SET);
    }

    fn knows(&self, caps: Caps) -> bool {
        TypeScript::knows(self, caps)
    }

    fn note(&self, key: &'static str) {
        self.note_walk(key);
    }

    fn needs(&self, def: DefId) -> Arc<[VarId]> {
        // kept by the `Sem`, with the tables it is made from, so a request asks only what no request has
        let reads = Reads::of(self);
        if let Some(found) = self.sem.needs_memo(def, reads) {
            return found;
        }
        let component = needs_of_component(self, def);
        self.sem.remember_needs(component, reads);
        self.sem
            .needs_memo(def, reads)
            .expect("the component holds the def asked")
    }

    fn needs_known(&self, def: DefId) -> Option<Arc<[VarId]>> {
        self.sem.needs_memo(def, Reads::of(self))
    }

    fn relevant(&self, def: DefId) -> Arc<[bool]> {
        // kept by the `Sem` beside `needs`: a fact of the code, worked out once per program
        let reads = Reads::of(self);
        if let Some(found) = self.sem.relevance_memo(def, reads) {
            return found;
        }
        let found: Arc<[bool]> = Arc::from(relevant(self, def));
        self.sem.remember_relevance(def, reads, Arc::clone(&found));
        found
    }

    fn trust(&self, var: VarId) -> Trust {
        // kept by the `Sem` beside `needs`: a fact of the code, worked out once per program, a component at a time
        if let Some(found) = self.sem.trust_memo(var) {
            return found;
        }
        self.sem.remember_trust(trust_of_component(self, var));
        self.sem
            .trust_memo(var)
            .expect("the component holds the variable asked")
    }

    fn trust_known(&self, var: VarId) -> Option<Trust> {
        self.sem.trust_memo(var)
    }

    fn capture(&self, mut list: Vec<(VarId, Value)>) -> (Option<Captures>, u32) {
        for (_, value) in list.iter_mut() {
            *value = anon_kinds(self, value);
        }
        self.nested.borrow_mut().intern(list)
    }

    fn captured(&self, captures: Captures) -> CaptureList {
        self.nested.borrow().get(captures).into()
    }

    fn object(
        &self,
        mut members: Vec<(Box<str>, Value)>,
        complete: bool,
    ) -> (Option<ObjectId>, u32) {
        for (_, value) in members.iter_mut() {
            *value = anon_kinds(self, value);
        }
        self.nested.borrow_mut().intern_object(members, complete)
    }

    fn object_data(&self, id: ObjectId) -> ObjectData {
        self.nested.borrow().object(id).clone()
    }

    fn module_value(&self, var: VarId) -> Value {
        let made = self.modules.borrow().get(&var.def).map(Rc::clone);
        let env = match made {
            Some(env) => env,
            None => {
                let Some(flow) = World::flow(self, var.def) else {
                    return Value::unknown();
                };
                let env = Rc::new(Env::new(flow, var.def, KeyData::default()));
                self.modules.borrow_mut().insert(var.def, Rc::clone(&env));
                env
            }
        };
        eval(self, &env, &Expr::Var(var))
    }

    fn member(&self, class: DefId, name: &str) -> MemberOf {
        self.sem.member_of_class(class, name, self.style)
    }

    fn bases(&self, class: DefId) -> Arc<[DefId]> {
        self.sem.bases(class, self.style)
    }

    fn field_functions(&self, class: DefId, name: &str) -> Option<Arc<FieldFunctions>> {
        self.sem.field_functions(class, name, self.style)
    }

    fn static_class_at(
        &self,
        def: DefId,
        site_index: usize,
        slot: Slot,
        value: &Expr,
    ) -> Option<DefId> {
        self.sem
            .static_class_at(def, site_index, slot, value, self.style)
    }

    /// A language with no walk to ask through (a fact of the code, the file's own variables): unknown. A walk evaluates in a `Walking`, which asks the solver.
    fn returns(&self, _def: DefId, _key: KeyId) -> Value {
        Value::unknown()
    }

    fn call_targets(&self, _env: &Env, _site: usize) -> Option<Arc<[CallTarget]>> {
        Some(Arc::from([CallTarget::Unknown]))
    }
}

/// What the context `env` is the walk of returns: the join of what each of its `return`s is, evaluated in the walk's env (`10-tc6` §2). Data for a body with
/// no `return` (the join of nothing is "nothing yet", and it is the value of a function that gives nothing back); unknown when the table cannot say.
fn returned(world: &Walking<'_, '_>, env: &Env) -> Value {
    let _origin = crate::probe::scope("returned");
    if !world.knows(Caps::RETURNS) {
        return Value::unknown();
    }
    match &env.flow.returns {
        Returns::Unknown => Value::unknown(),
        Returns::Of(returned) => returned
            .iter()
            .map(|expr| eval(world, env, expr))
            .reduce(|a, b| join(world, &a, &b))
            .unwrap_or_else(Value::data),
    }
}

/// What the context of a file's own code gives back: the value of each row of its table (`Flow::vars`), solved in its walk's env. Behind `Caps::FILES` (step 6,
/// off by default, D93): when files are not asked (`TypeScript::asks_files`) it is unknown and the rows are not solved (nothing reads it then:
/// `World::module_value` takes the other way).
fn file_rows(world: &Walking<'_, '_>, env: &Env) -> Ret {
    if !world.asks_files() {
        return Ret::Func(Value::unknown());
    }
    Ret::File(crate::eval::variables(world, env))
}

/// What a context gives back (`09-return-values` §6.1, `10-tc6` §5): a function's value, or, for a file's own code, the value of each of its variables.
///
/// The second is step 6's and is behind `Caps::FILES`, off by default (D93): then no file's walk answers `File`.
///
/// Why one type for both: the solver's `Lang::Ret` is one type per language, and a file's code is a context like a function's (`Entry::File` is a `Func` with no
/// outline index). A variable of a file is asked **through the handle**, like a return value, so a value read inside a cycle is the value so far and nothing
/// is kept past the walk that read it.
///
/// "Nothing yet" and "widest" need no variant of their own: `pending()` is `Func(nothing)` and `widest()` is `Func(wide)`, and a `Func` read as a file means "this
/// value in every row" (`Ret::row`). With `FILES` on, a file's walk that is not cut answers `File`.
///
/// > 🦀 `Arc<[Value]>` is a shared slice: cloning a `Ret` (the solver keeps one per context and hands copies to askers) copies a pointer, not the rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Ret {
    /// What a function returns.
    Func(Value),
    /// The value of each row of a file's table (`Flow::vars`), by row index.
    File(Arc<[Value]>),
}

impl Ret {
    /// A function's value; unknown for a file's variables (nothing asks a file for its return value).
    pub(crate) fn value(&self) -> Value {
        match self {
            Ret::Func(value) => value.clone(),
            Ret::File(_) => Value::unknown(),
        }
    }

    /// Row `row` of a file's variables. A `Func` is that value in every row: "nothing yet", "widest", and unknown (a context that was cut). A row the file does
    /// not have is unknown.
    pub(crate) fn row(&self, row: usize) -> Value {
        match self {
            Ret::Func(value) => value.clone(),
            Ret::File(rows) => rows.get(row).cloned().unwrap_or_else(Value::unknown),
        }
    }

    /// Every value it holds: for the probes.
    pub(crate) fn values(&self) -> &[Value] {
        match self {
            Ret::Func(value) => std::slice::from_ref(value),
            Ret::File(rows) => rows,
        }
    }
}

impl<'p> Lang for TypeScript<'p> {
    /// The engine answers with the type checker.
    const BASIS: Basis = Basis::Type;
    type Func = Func<'p>;
    type Key = Key;
    /// What a context returns (TC6, `10-tc6` §2): the join of its `return`s' values, or unknown (the layer off, a body the table cannot say).
    type Ret = Ret;
    type Counts = Counts<'p>;

    fn describe(&self, f: Self::Func) -> DefInfo {
        let info = self.sem.describe(f, self.style);
        if self.sem.has_a_marker_it_does_not_own(f, self.style) {
            self.demoted.borrow_mut().insert(info.id.clone());
        }
        info
    }

    fn digest(&self, key: &Self::Key) -> [u8; 16] {
        self.keys.borrow().digest(*key)
    }

    /// "Nothing yet" (`09-return-values` §5 rule 1, §11.1): its own value, the bottom of every join, not data. Never unknown: an early unknown would stay.
    fn pending(&self) -> Ret {
        Ret::Func(Value::nothing())
    }

    fn widest(&self) -> Ret {
        Ret::Func(Value::wide())
    }

    /// A round's value joined with the last (`09-return-values` §5, D92): an object cut at the depth limit is written as less than the object that held it
    /// (`wrap(e)` with `e.cause` an object two deep), so the walk's own value can go down, and a group whose value goes up and down never settles.
    ///
    /// For a file the join is row by row; a `Func` against a file's rows is that value in every row (`Ret::row`), so "nothing yet" joined with the first round is
    /// the first round.
    fn grow(&self, last: &Ret, next: Ret) -> Ret {
        match (last, next) {
            (Ret::Func(last), Ret::Func(next)) => Ret::Func(join(self, last, &next)),
            (last, Ret::File(next)) => Ret::File(
                next.iter()
                    .enumerate()
                    .map(|(row, next)| join(self, &last.row(row), next))
                    .collect(),
            ),
            (Ret::File(last), Ret::Func(next)) => {
                Ret::File(last.iter().map(|last| join(self, last, &next)).collect())
            }
        }
    }

    /// Add what a drawn context's walk counted (`09-return-values` §5.1). The only place that writes `notes`, `handed`, `emptied`, `replaced` and `defs_walked`
    /// for a walk. In the order the contexts are drawn, breadth-first from the entries: a context walked only for its value is in none of these.
    fn count(&self, counts: &Counts<'p>) {
        let mut notes = self.notes.borrow_mut();
        for (&key, &n) in &counts.walk {
            add_to(&mut notes, key, n);
        }
        // what the body has: the same in every context of the def, so the first context drawn of the def counts it
        let first = counts
            .def
            .is_none_or(|def| self.defs_walked.borrow_mut().insert(def));
        if first {
            for (&key, &n) in &counts.body {
                add_to(&mut notes, key, n);
            }
        }
        drop(notes);
        Self::merge_handed(&mut self.handed.borrow_mut(), counts.handed.clone());
        self.emptied
            .borrow_mut()
            .extend(counts.emptied.iter().cloned());
        self.replaced
            .borrow_mut()
            .extend(counts.replaced.iter().cloned());
    }

    fn probe_show(&self, f: Self::Func, key: &Self::Key, ret: Option<&Ret>) -> String {
        let digest = self.digest(key);
        let name = self.sem.describe(f, self.style).qname;
        match ret {
            Some(ret) => {
                // an object is a number into the table; a probe wants its members too
                let objects: Vec<String> = ret
                    .values()
                    .iter()
                    .flat_map(|value| value.known())
                    .filter_map(|one| match one {
                        One::Object(id) => {
                            let data = self.nested.borrow().object(*id).clone();
                            Some(format!("{id:?} = {data:?}"))
                        }
                        _ => None,
                    })
                    .collect();
                format!(
                    "{name} @{:02x}{:02x}{:02x}{:02x} = {ret:?} {objects:?}",
                    digest[0], digest[1], digest[2], digest[3]
                )
            }
            None => format!(
                "{name} @{:02x}{:02x}{:02x}{:02x}",
                digest[0], digest[1], digest[2], digest[3]
            ),
        }
    }

    fn probe_callable(&self, ret: &Ret) -> bool {
        ret.values().iter().any(|value| {
            value
                .known()
                .iter()
                .any(|one| !matches!(one, One::Undefined))
        })
    }

    fn walk(
        &self,
        f: Self::Func,
        key: &Self::Key,
        ask: &dyn Ask<Self>,
        cancel: &Cancel,
    ) -> Summary<Self> {
        #[cfg(test)]
        self.walked.borrow_mut().push((f, *key));
        #[cfg(feature = "__testing")]
        crate::probe::walked();
        // the layer on: this body's table, read once per program and kept (`Sem::flow`); off, nothing is read at all
        let def = self.sem.def_id(f);
        // what this walk counts goes into a value of its own, returned in the summary
        self.walking.borrow_mut().push(Counts {
            def: Some(def),
            ..Counts::none()
        });
        let env = self.layer.and_then(|_| World::flow(self, def)).map(|flow| {
            // what reading the table met of a kind the views do not handle, said at every walk as `walk::body` says the body's own
            self.note_body_n(UNHANDLED_KEY, flow.unhandled);
            if self.knows(Caps::LOCALS) {
                self.note_body_n(VARIABLE_WRITE_UNMODELLED, flow.unmodelled);
            }
            Env::new(flow, def, self.keys.borrow().data(*key).clone())
        });
        // the walk's own world: this language, and the handle that answers what other contexts return (`10-tc6` §4)
        let walking = Walking::new(self, ask, f);
        let mut summary = walk::body(&walking, f, env.as_ref(), cancel);
        // what this context gives back. Evaluated before the counts are taken, so what evaluating it counts is this walk's. A cut summary is never reused.
        // With `Caps::FILES` a file's own code gives back its variables (`10-tc6` §5), solved in this walk's env like any body's rows; a function, the join of its `return`s.
        summary.returns = match (&env, summary.cut) {
            (Some(env), None) if def.index().is_none() => file_rows(&walking, env),
            (Some(env), None) => Ret::Func(returned(&walking, env)),
            _ => Ret::Func(Value::unknown()),
        };
        #[cfg(feature = "__testing")]
        crate::probe::gave(def, *key, summary.returns.values());
        summary.counts = self
            .walking
            .borrow_mut()
            .pop()
            .expect("the counts this walk pushed");
        summary
    }
}

/// The context graph under `entry`, a def in `file` (relative to the project's root): every function it reaches, as far as the limits allow. `None`
/// when there is no such def (no such file, no such qualname, or fewer than `occurrence + 1` defs with it). The tree and the wire are views of this
/// graph (`analyzer_core::render`).
pub fn call_graph(
    project: &Project,
    file: &str,
    entry: &Entry<'_>,
    opts: &Options,
    cancel: &Cancel,
) -> Option<Graph> {
    graph_within(project, file, entry, opts, &Budget::default(), cancel)
}

/// `call_graph` and `Session::graph` in one place, so they cannot drift: the graph under `entry`, walked no further than `budget`. With
/// `Budget::default()` it is `call_graph`'s.
pub(crate) fn graph_within(
    project: &Project,
    file: &str,
    entry: &Entry<'_>,
    opts: &Options,
    budget: &Budget,
    cancel: &Cancel,
) -> Option<Graph> {
    graph_solved(project, file, entry, opts, budget, cancel).map(|(graph, _)| graph)
}

/// `graph_within`, and what the walk knew that the graph does not say (`TypeScript::emptied_sites`, `replaced_sites`), for `typescript_analysis::testing`.
#[cfg(feature = "__testing")]
pub(crate) fn graph_and_walk(
    project: &Project,
    file: &str,
    entry: &Entry<'_>,
    opts: &Options,
    budget: &Budget,
    cancel: &Cancel,
) -> Option<(Graph, crate::testing::Walked)> {
    let (graph, solver) = graph_solved(project, file, entry, opts, budget, cancel)?;
    let walked = crate::testing::Walked {
        emptied: solver.lang().emptied_sites(),
        replaced: solver.lang().replaced_sites(),
        solve: solver.report(),
        asks: crate::probe::take(),
    };
    Some((graph, walked))
}

/// The graph under `entry`, and the solver that made it (its language holds what the walk noted).
fn graph_solved<'p>(
    project: &'p Project,
    file: &str,
    entry: &Entry<'_>,
    opts: &Options,
    budget: &Budget,
    cancel: &Cancel,
) -> Option<(Graph, Solver<TypeScript<'p>>)> {
    let sem = &project.sem;
    let func = match *entry {
        Entry::Def {
            qualname,
            occurrence,
        } => sem.entry(file, qualname, occurrence, opts.marker)?,
        // the file's own code (D32): the module, a def of its own
        Entry::File => sem.file_entry(file)?,
        _ => return None,
    };
    #[cfg(feature = "__testing")]
    let _ = crate::probe::take();
    let lang = TypeScript::new(sem, opts.marker).with_layer(opts.precision.layer());
    // what the walk of a body says it counted is in `lang`'s notes; what the request itself met (a class entry's construction) is said here
    let ((solver, mut graph), unhandled) = counted(|| {
        let start = start_of(&lang, func);
        let mut solver = Solver::new(lang, opts.limits.clone());
        let graph = solver.graph_within(&[start], budget, cancel);
        (solver, graph)
    });
    solver.lang().note_body_n(UNHANDLED_KEY, unhandled);
    finish(&mut graph, solver.lang());
    Some((graph, solver))
}

/// Where a request for `func` starts. A class is a construction, as at a `new C()` site (D25): its tree is its constructor's calls, not the class def's body,
/// and what the construction counts is counted here, so the entry and the site agree.
pub(crate) fn start_of<'p>(lang: &TypeScript<'p>, func: Func<'p>) -> Start<TypeScript<'p>> {
    if lang.sem.kind_of(func, lang.style) == DefKind::Class {
        let (class, init) = walk::construction(lang, func, false);
        Start::Construct { class, init }
    } else {
        Start::Call(func, KeyId::OPEN)
    }
}

/// What a graph has beyond its edges: each unresolved edge's reason in `Stats.language` (a count is what the edges say), the notes the walk kept, and the
/// defs handed over and not called.
fn finish(graph: &mut Graph, lang: &TypeScript<'_>) {
    let mut reasons: BTreeMap<String, u64> = BTreeMap::new();
    for edge in &graph.edges {
        if let EdgeTo::Unresolved(reason) = &edge.to {
            *reasons.entry(reason.as_str().to_owned()).or_default() += 1;
        }
    }
    graph.stats.language.extend(reasons);
    for (key, count) in lang.notes.borrow().iter() {
        graph.stats.language.insert((*key).to_owned(), *count);
    }
    count_handed_over(graph, lang);
    count_duplicate_markers(graph, lang);
    // the two checks that were debug-only, real in every build: a handle refused (the site answered "cannot say") and two keys with one digest
    let refused = lang.sem.checker_busy() - lang.checker_busy_at_start;
    if refused > 0 {
        graph
            .stats
            .language
            .insert(CHECKER_REFUSED.to_owned(), refused);
    }
    let collisions = lang.keys.borrow().collisions();
    if collisions > 0 {
        graph
            .stats
            .language
            .insert(KEY_DIGEST_COLLISION.to_owned(), collisions);
    }
}

/// `Stats.language`: the checker handles a request asked for while one was out, each refused (`Sem::try_checker`).
const CHECKER_REFUSED: &str = "checker_refused";
/// `Stats.language`: the keys of a request that were given a digest an earlier key had (`Keys::seen_before`).
const KEY_DIGEST_COLLISION: &str = "key_digest_collision";

/// The defs of the graph named by where they are because another def of their file owns their marker (D34), once each. Only when there is one, so a graph
/// with none is what it was.
fn count_duplicate_markers(graph: &mut Graph, lang: &TypeScript<'_>) {
    let demoted = lang.demoted.borrow();
    let count = graph
        .defs
        .iter()
        .filter(|def| demoted.contains(&def.id))
        .count() as u64;
    if count > 0 {
        graph
            .stats
            .language
            .insert(walk::DUPLICATE_MARKER.to_owned(), count);
    }
}

/// The defs the walked bodies hand over that no edge of the graph reaches, with whether each was written inside an expression. Sorted, so what is
/// listed from it is the same every time (rule 9).
fn handed_not_called(graph: &Graph, lang: &TypeScript<'_>) -> Vec<(StableDef, bool)> {
    let reached: FxHashSet<&StableDef> = graph
        .edges
        .iter()
        .filter_map(|edge| match &edge.to {
            EdgeTo::Context(id, _) => Some(&id.func),
            EdgeTo::Construct { init: Some(id), .. } => Some(&id.func),
            _ => None,
        })
        .collect();
    let mut found: Vec<(StableDef, bool)> = lang
        .handed
        .borrow()
        .iter()
        .filter(|(id, _)| !reached.contains(id))
        .map(|(id, written)| (id.clone(), *written))
        .collect();
    found.sort();
    found
}

/// The defs the walked bodies hand over that no edge of the graph reaches, in `Stats.language`: written inside an expression, and referenced by name. A
/// count only (for the owner's decision on how a handed-over def shows in the tree): no edge, node or context is added.
fn count_handed_over(graph: &mut Graph, lang: &TypeScript<'_>) {
    let found = handed_not_called(graph, lang);
    let written = found.iter().filter(|(_, written)| *written).count() as u64;
    let named = found.len() as u64 - written;
    for (key, count) in [
        (walk::WRITTEN_NOT_CALLED, written),
        (walk::NAMED_NOT_CALLED, named),
    ] {
        if count > 0 {
            graph.stats.language.insert(key.to_owned(), count);
        }
    }
}

/// What a graph is made of, and why its unresolved edges are unresolved. A missing edge is explained by a number here, not by reading the code.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Breakdown {
    /// Edges that call a def of the project. A def handed over is not one (`passed`).
    pub calls: u64,
    /// Edges that hand a def over and do not call it (D22): in the graph, walked, and never counted as a call.
    pub passed: u64,
    pub constructs: u64,
    pub externals: u64,
    pub unresolved: u64,
    /// `unresolved` by reason; the values sum to `unresolved`.
    pub reasons: BTreeMap<String, u64>,
    /// A construction with no `init` because its base classes could not be followed (`inherited_constructor_external`, `inherited_constructor_unknown`,
    /// from `Stats.language`). The edge is a known class, so it is not `unresolved`, but it is not complete. Only these two keys: the heading of `Display`
    /// says what they are, so another counter is added to a field of its own.
    pub notes: BTreeMap<String, u64>,
    /// `function_typed_value` by where the function comes from, the leftmost name of the callee (`from_parameter`, `from_call_result`, `from_this`,
    /// `from_other`, from `Stats.language`): the values sum to `reasons["function_typed_value"]`. Only the origins above 0.
    pub function_typed: BTreeMap<String, u64>,
    /// Calls of a function a library made (`setOpen` from `useState`), drawn as an `External` named after the call that made it (D56, policy row `library-made`):
    /// `Stats.language["library_made_function"]`, said only when above 0. Not unresolved, and no longer in `function_typed` either.
    pub library_made: u64,
    /// Defs a walked body hands over that no edge of the graph reaches, written inside an expression (`run({ onSuccess() {} })`, a property arrow of a
    /// literal passed on) and referenced by name (`onClick={handleClose}`). Counted once per def. Neither is an unresolved edge: the def is known and
    /// is not in the tree, because nothing calls it.
    pub handed_written: u64,
    pub handed_named: u64,
    /// Calls into a **source** file outside the root (D33): an `External` edge named by its path from the root (`../shared/lib.ts`), once per target of a
    /// site. A body was there to walk and was not. A declaration file out there is `External` too and is not counted: it has no body.
    pub outside_root: u64,
    /// Defs of the graph whose marker another def **of the same file** owns, earlier in source order (D34): each is named by where it is, as a def with
    /// no marker is, and counted once. The outline still reports the marker on both.
    pub duplicate_marker: u64,
    /// Places where a body hands over a signature that has no body (`use(w.write)` with `w` an interface, a type literal's method, an abstract method): no edge,
    /// nothing to enter (D43). From `Stats.language["signature_passed"]`, said only when above 0.
    pub signature_passed: u64,
    /// Nodes of a kind that an engine accessor does not handle, met where the code expected one (`engine_kind_unhandled`): a missing answer, never expected, said
    /// only when above 0.
    pub engine_kind_unhandled: u64,
    /// Defs that share an id with an earlier one **across files** and were dropped by the graph (`Stats::merged_defs`, D34 rule 2): their calls are drawn under
    /// the first. Nothing is renamed across files, because an id must not depend on what the request reaches.
    pub merged_defs: u64,
    /// What a body hands over or calls that **no edge covers**, per occurrence, by kind (D22 step 5): `element_access` (a function handed over by `a["k"]`),
    /// `bind` (handed over bound: `f.bind(…)`, `obj.m.bind(obj)`), `call_apply` (called through `call` or `apply`), `class` (a class named where a value is handed
    /// over). Only the kinds above 0. A count, not an edge: the def is known and is not in the tree.
    pub uncovered: BTreeMap<String, u64>,
    pub contexts: u64,
    pub walks: u64,
    pub reuse_hits: u64,
    /// Cuts by the name of the limit.
    pub cuts: BTreeMap<String, u64>,
    /// Contexts the request's budget stopped at (`Stats::frontier`): listed and not walked. Not in `cuts`, which are the solver's limits; the `cuts in the
    /// graph` line says both.
    pub frontier: u64,
}

/// Count the edges of `graph` by kind, and the unresolved ones by reason.
pub fn breakdown(graph: &Graph) -> Breakdown {
    let mut summary = Breakdown {
        contexts: graph.stats.contexts,
        walks: graph.stats.walks,
        reuse_hits: graph.stats.reuse_hits,
        frontier: graph.stats.frontier,
        cuts: graph
            .stats
            .cuts
            .iter()
            .map(|(cut, count)| (format!("{cut:?}"), *count))
            .collect(),
        ..Breakdown::default()
    };
    for edge in &graph.edges {
        match &edge.to {
            EdgeTo::Context(..) if edge.passed => summary.passed += 1,
            EdgeTo::Context(..) => summary.calls += 1,
            EdgeTo::Construct { .. } => summary.constructs += 1,
            EdgeTo::External(..) => summary.externals += 1,
            EdgeTo::Unresolved(reason) => {
                summary.unresolved += 1;
                *summary
                    .reasons
                    .entry(reason.as_str().to_owned())
                    .or_default() += 1;
            }
            // an edge kind the core adds later is not counted here until this function says what it is
            _ => {}
        }
    }
    let language = |key: &str| graph.stats.language.get(key).copied().unwrap_or(0);
    summary.handed_written = language(walk::WRITTEN_NOT_CALLED);
    summary.handed_named = language(walk::NAMED_NOT_CALLED);
    summary.library_made = language(walk::LIBRARY_MADE);
    summary.outside_root = language(walk::OUTSIDE_ROOT);
    summary.duplicate_marker = language(walk::DUPLICATE_MARKER);
    summary.signature_passed = language(walk::SIGNATURE_PASSED);
    summary.engine_kind_unhandled = language(UNHANDLED_KEY);
    summary.merged_defs = graph.stats.merged_defs;
    summary.function_typed = FunctionOrigin::ALL
        .iter()
        .filter_map(|origin| {
            let key = origin.counter();
            let count = graph.stats.language.get(key).copied()?;
            Some((key.strip_prefix("function_typed_value_")?.to_owned(), count))
        })
        .collect();
    summary.uncovered = graph
        .stats
        .language
        .iter()
        .filter_map(|(key, count)| Some((key.strip_prefix("uncovered_")?.to_owned(), *count)))
        .collect();
    summary.notes = graph
        .stats
        .language
        .iter()
        .filter(|(key, _)| {
            key.as_str() == walk::INHERITED_EXTERNAL || key.as_str() == walk::INHERITED_UNKNOWN
        })
        .map(|(key, count)| (key.clone(), *count))
        .collect();
    summary
}

impl fmt::Display for Breakdown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "breakdown:")?;
        write!(
            f,
            "  edges: {} call, {} construct, {} external, {} unresolved",
            self.calls, self.constructs, self.externals, self.unresolved
        )?;
        // said only when there is one, so the breakdown of a graph with none is what it was
        if self.passed > 0 {
            write!(f, ", {} passed", self.passed)?;
        }
        writeln!(f)?;
        if !self.reasons.is_empty() {
            writeln!(f, "  unresolved by reason:")?;
            for (reason, count) in &self.reasons {
                writeln!(f, "    {reason}: {count}")?;
            }
        }
        if !self.function_typed.is_empty() {
            writeln!(
                f,
                "  function_typed_value, by where the function comes from:"
            )?;
            // `ALL` is every origin, so none is left out
            for origin in FunctionOrigin::ALL {
                let key = origin
                    .counter()
                    .strip_prefix("function_typed_value_")
                    .unwrap_or_default();
                if let Some(count) = self.function_typed.get(key) {
                    writeln!(f, "    {}: {count}", origin.label())?;
                }
            }
        }
        if self.library_made > 0 {
            writeln!(
                f,
                "  library-made functions (named after the call that made them): {}",
                self.library_made
            )?;
        }
        if !self.notes.is_empty() {
            writeln!(f, "  constructions with no constructor entered, by why:")?;
            for (note, count) in &self.notes {
                writeln!(f, "    {note}: {count}")?;
            }
        }
        if !self.uncovered.is_empty() {
            // the keys are the counters' names less the prefix `breakdown` took off; `ALL` is every kind, so none is left out
            let parts: Vec<String> = Uncovered::ALL
                .iter()
                .filter_map(|kind| {
                    let key = kind.counter().strip_prefix("uncovered_")?;
                    Some(format!("{} {}", kind.label(), self.uncovered.get(key)?))
                })
                .collect();
            writeln!(
                f,
                "  not covered by an edge (counted, not drawn): {}",
                parts.join(", ")
            )?;
        }
        // said only when there is one, so every other breakdown is what it was
        if self.duplicate_marker > 0 {
            writeln!(
                f,
                "  defs named by where they are, because a def of the same file owns their marker: {}",
                self.duplicate_marker
            )?;
        }
        if self.merged_defs > 0 {
            writeln!(
                f,
                "  defs dropped because an earlier def has their id (their calls are drawn under it): {}",
                self.merged_defs
            )?;
        }
        if self.signature_passed > 0 {
            writeln!(
                f,
                "  signatures handed over, with no body to enter (counted, not drawn): {}",
                self.signature_passed
            )?;
        }
        if self.engine_kind_unhandled > 0 {
            writeln!(
                f,
                "  nodes of a kind the engine's accessors do not handle, met where one was expected: {}",
                self.engine_kind_unhandled
            )?;
        }
        if self.outside_root > 0 {
            writeln!(
                f,
                "  calls into source outside the root, not walked: {}",
                self.outside_root
            )?;
        }
        if self.handed_written + self.handed_named > 0 {
            writeln!(
                f,
                "  defs handed over and not called: {} written inside an expression, {} referenced by name",
                self.handed_written, self.handed_named
            )?;
        }
        writeln!(
            f,
            "  contexts {}, bodies walked {}, summaries reused {}",
            self.contexts, self.walks, self.reuse_hits
        )?;
        // the budget's stop first, then the solver's limits: the line says "none" only when neither cut anything
        let mut cuts: Vec<String> = Vec::new();
        if self.frontier > 0 {
            cuts.push(format!(
                "the budget stopped at {} (listed, not walked)",
                self.frontier
            ));
        }
        if !self.cuts.is_empty() {
            let limits: Vec<String> = self
                .cuts
                .iter()
                .map(|(cut, count)| format!("{cut} {count}"))
                .collect();
            cuts.push(limits.join(", "));
        }
        if cuts.is_empty() {
            writeln!(f, "  cuts in the graph: none")
        } else {
            writeln!(f, "  cuts in the graph: {}", cuts.join("; "))
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    /// The handle of a test that walks one body alone: nothing is asked of it.
    pub(crate) struct Nothing;

    impl analyzer_core::solve::Ask<TypeScript<'_>> for Nothing {
        fn returns(&self, _: Func<'_>, _: &KeyId) -> Option<super::Ret> {
            None
        }
    }

    use std::collections::HashSet;
    use std::path::Path;

    use analyzer_core::graph::{Reason, Site, StableDef, Status};
    use analyzer_core::outline::DefKind;
    use analyzer_testkit::graph::check_invariants;

    use super::*;

    const STYLE: MarkerStyle<'static> = MarkerStyle {
        label: "ID",
        placement: analyzer_core::edit::Placement::Docstring,
    };

    /// A key that names a def of no program this one knows is the open key, counted, and a key of known defs is interned as before (`intern_key` never fails).
    #[test]
    fn a_key_that_names_an_unknown_def_is_the_open_key() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/keys");
        let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
        let lang = TypeScript::new(&sem, STYLE);
        let known = sem.def_id(sem.entry("src/main.ts", "run", 0, STYLE).unwrap());
        // a def number of another program
        let unknown = DefId::new(u32::MAX, 0, Some(0));
        let key = |def: DefId| KeyData {
            params: vec![Value::of([One::Fn(def)], false)].into(),
            ..KeyData::default()
        };
        let good = lang.intern_key(key(known));
        assert_ne!(good, KeyId::OPEN);
        assert!(lang.notes.borrow().get(KEY_NAMES_UNKNOWN_DEF).is_none());
        assert_eq!(lang.intern_key(key(unknown)), KeyId::OPEN);
        assert_eq!(lang.notes.borrow().get(KEY_NAMES_UNKNOWN_DEF), Some(&1));
        // the same inside a captured variable
        let var = VarId {
            def: unknown,
            at: 0,
        };
        let captured = KeyData {
            captured: vec![(var, Value::data())].into(),
            ..KeyData::default()
        };
        assert_eq!(lang.intern_key(captured), KeyId::OPEN);
        assert_eq!(lang.notes.borrow().get(KEY_NAMES_UNKNOWN_DEF), Some(&2));
    }

    /// Cost step C1-2: a callee names a def at the top of its file; to know it is not nested, its table is not needed, so with the layer on a request for
    /// `main` at depth 1 builds the tables of `main` and `callee` (the walked ones) and never `top`'s.
    #[test]
    fn a_top_level_def_named_by_a_callee_gets_no_table() {
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cost-top-level-named");
        let project = Project::open(&root, Path::new("src/main.ts")).unwrap();
        let graph = graph_within(
            &project,
            "src/main.ts",
            &Entry::Def {
                qualname: "main",
                occurrence: 0,
            },
            &Options::new(STYLE),
            &Budget::new(Some(1), None),
            &Cancel::new(),
        )
        .unwrap();
        assert!(!graph.edges.is_empty());
        let id = |qualname: &str| {
            let func = project
                .sem
                .entry("src/main.ts", qualname, 0, STYLE)
                .unwrap();
            project.sem.def_id(func)
        };
        assert!(project.sem.has_flow(id("callee")), "callee is walked");
        assert!(!project.sem.has_flow(id("top")), "top's table was built");
    }

    /// D64: a caller that names no precision gets the layer. Nothing else pins which variant is the default.
    #[test]
    fn the_default_precision_is_the_layer() {
        assert_eq!(Precision::default(), Precision::Precise);
        assert_eq!(Options::new(STYLE).precision, Precision::Precise);
    }

    #[test]
    fn the_switch_maps_to_the_layer() {
        assert_eq!(Precision::Default.layer(), None);
        assert_eq!(Precision::Precise.layer(), Some(Caps::BUILT));
        assert_eq!(
            Caps::BUILT,
            Caps::PARAMS
                | Caps::LOCALS
                | Caps::CAPTURES
                | Caps::MODULES
                | Caps::RELEVANCE
                | Caps::OBJECTS
                | Caps::INSTANCES
                | Caps::RETURNS
        );
    }

    /// Body notes count in a def's first walk and in no later one (`note_body`); a context's own notes in every walk; and outside a walk everything counts,
    /// also after a walk that was not the def's first (`call_graph` and `start_of` note there).
    #[test]
    fn a_body_note_is_dropped_in_a_later_walk_of_the_def_and_counts_again_outside_any_walk() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/two-keys");
        let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
        let run = sem.entry("src/main.ts", "run", 0, STYLE).unwrap();
        let lang = TypeScript::new(&sem, STYLE);
        let said = |lang: &TypeScript<'_>, key: &str| lang.notes.borrow().get(key).copied();
        // the solver adds what a walk counted where its context is drawn (`Lang::count`): this plays that part
        let walk = || {
            let summary = Lang::walk(&lang, run, &KeyId::OPEN, &Nothing, &Cancel::new());
            lang.count(&summary.counts);
        };
        walk();
        assert_eq!(said(&lang, "uncovered_bind"), Some(1), "the first walk");
        // the same def again: its own `bind` is not counted twice
        walk();
        assert_eq!(said(&lang, "uncovered_bind"), Some(1), "a later walk");
        // outside a walk: the flag is back, so a body note counts, and a context's note always does
        lang.note_body("probe_body");
        lang.note_walk("probe_walk");
        assert_eq!(said(&lang, "probe_body"), Some(1), "outside a walk");
        assert_eq!(said(&lang, "probe_walk"), Some(1));
    }

    /// `09-return-values` §5.1: a walk writes nothing into the language; `count` adds what its summary carries. With two summaries of one def, the one walked
    /// second counted first (the breadth-first order need not be the order of the walks), the def's body notes are counted once, by whichever is counted first,
    /// and every summary's own notes are counted.
    #[test]
    fn counts_are_added_by_count_and_a_def_s_body_notes_only_once() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/two-keys");
        let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
        let run = sem.entry("src/main.ts", "run", 0, STYLE).unwrap();
        let lang = TypeScript::new(&sem, STYLE);
        let said = |key: &str| lang.notes.borrow().get(key).copied();
        let walk = || Lang::walk(&lang, run, &KeyId::OPEN, &Nothing, &Cancel::new());
        // two walks of one def, in this order; each notes the body's `uncovered_bind`; each also did something of its own
        let mut first = walk();
        let mut second = walk();
        first.counts.walk.insert("probe_first", 1);
        second.counts.walk.insert("probe_second", 1);
        assert_eq!(
            lang.notes.borrow().len(),
            0,
            "a walk counts nothing in the language"
        );
        assert!(lang.emptied.borrow().is_empty() && lang.defs_walked.borrow().is_empty());
        assert_eq!(first.counts.body.get("uncovered_bind"), Some(&1));
        assert_eq!(second.counts.body.get("uncovered_bind"), Some(&1));
        // the second walk is the first to be drawn
        lang.count(&second.counts);
        assert_eq!(said("uncovered_bind"), Some(1));
        assert_eq!(said("probe_second"), Some(1));
        assert_eq!(said("probe_first"), None);
        lang.count(&first.counts);
        assert_eq!(said("uncovered_bind"), Some(1), "the body counted once");
        assert_eq!(said("probe_first"), Some(1), "its own notes counted");
        assert_eq!(said("probe_second"), Some(1));
    }

    #[test]
    fn the_layer_reads_a_table_only_when_it_is_on() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/handed-over");
        let walked = |layer: Option<Caps>| {
            let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
            let f = sem
                .entry("src/main.ts", "constArrowCalled", 0, STYLE)
                .unwrap();
            let lang = TypeScript::new(&sem, STYLE).with_layer(layer);
            Lang::walk(&lang, f, &KeyId::OPEN, &Nothing, &Cancel::new());
            // `def_id` gives a file a number; it does not read a table
            sem.has_flow(sem.def_id(f))
        };
        assert!(!walked(None), "the layer off reads no table");
        assert!(
            walked(Some(Caps::empty())),
            "the layer on, even with no bit, reads it"
        );
    }

    #[test]
    fn a_passed_edge_is_not_counted_as_a_call_and_the_breakdown_says_it_is_passed() {
        use analyzer_core::graph::{Basis, Context, ContextId, DefInfo, Edge, Root};
        let id = |name: &str| ContextId::of(StableDef::Marked(name.to_owned()));
        let row = |name: &str| {
            DefInfo::new(
                StableDef::Marked(name.to_owned()),
                name,
                name,
                0,
                DefKind::Function,
                "m.ts",
                analyzer_core::text::Span::new(0, 1),
            )
        };
        let to = |name: &str| EdgeTo::Context(id(name), Basis::Type);
        let graph = Graph::new(
            vec![Root::Context(id("main"))],
            vec![row("main"), row("a"), row("b")],
            vec![
                Context::new(id("main")),
                Context::new(id("a")),
                Context::new(id("b")),
            ],
            vec![
                Edge::new(id("main"), Site::new(0, 1), to("a")),
                Edge::passed(id("main"), Site::new(2, 3), to("a")),
                Edge::passed(id("main"), Site::new(4, 5), to("b")),
            ],
            analyzer_core::graph::Stats::default(),
        );
        let summary = breakdown(&graph);
        assert_eq!((summary.calls, summary.passed), (1, 2));
        assert!(
            summary
                .to_string()
                .contains("1 call, 0 construct, 0 external, 0 unresolved, 2 passed"),
            "{summary}"
        );
        // a graph with none prints the line it always did
        let plain = Graph::new(
            vec![Root::Context(id("main"))],
            vec![row("main"), row("a")],
            vec![Context::new(id("main")), Context::new(id("a"))],
            vec![Edge::new(id("main"), Site::new(0, 1), to("a"))],
            analyzer_core::graph::Stats::default(),
        );
        assert!(
            breakdown(&plain)
                .to_string()
                .contains("1 call, 0 construct, 0 external, 0 unresolved\n"),
        );
    }

    #[test]
    fn a_def_a_walk_hands_over_that_no_edge_reaches_is_counted_once_as_written_or_named() {
        // The cross-check of D22: every hand-over has an edge now, so nothing reaches this count through the walk. Here the record is made by hand,
        // as a def the edge builder missed would leave it.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/resolve");
        let project = Project::open(&root, Path::new("src/main.ts")).unwrap();
        let entry = Entry::Def {
            qualname: "callers",
            occurrence: 0,
        };
        let mut opts = Options::new(STYLE);
        opts.precision = Precision::Default;
        let mut graph = call_graph(&project, "src/main.ts", &entry, &opts, &Cancel::new()).unwrap();
        assert!(!graph.stats.language.contains_key("def_written_not_called"));
        let lang = TypeScript::new(&project.sem, STYLE);
        // two defs the graph has no edge to: one written inside an expression, one named
        lang.handed
            .borrow_mut()
            .insert(StableDef::Marked("NOT-IN-THE-GRAPH-1".into()), true);
        lang.handed
            .borrow_mut()
            .insert(StableDef::Marked("NOT-IN-THE-GRAPH-2".into()), false);
        count_handed_over(&mut graph, &lang);
        assert_eq!(graph.stats.language.get("def_written_not_called"), Some(&1));
        assert_eq!(graph.stats.language.get("def_named_not_called"), Some(&1));
        let text = breakdown(&graph).to_string();
        assert!(
            text.contains(
                "handed over and not called: 1 written inside an expression, 1 referenced by name"
            ),
            "{text}"
        );
    }

    #[test]
    fn a_def_with_no_node_is_one_unresolved_edge_and_a_count_not_an_empty_body() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/resolve");
        let project = Project::open(&root, Path::new("src/main.ts")).unwrap();
        let func = project
            .sem
            .entry("src/main.ts", "callers", 0, STYLE)
            .unwrap();
        // as if the outline and the program's tree had disagreed about this def
        project.sem.forget_node_of(func, STYLE);
        let entry = Entry::Def {
            qualname: "callers",
            occurrence: 0,
        };
        let mut options = Options::new(STYLE);
        options.precision = Precision::Default;
        let graph = call_graph(&project, "src/main.ts", &entry, &options, &Cancel::new()).unwrap();
        check_invariants(&graph);
        assert_eq!(graph.edges.len(), 1);
        assert_eq!(
            graph.edges[0].to,
            EdgeTo::Unresolved(Reason::new("def_without_node"))
        );
        assert_eq!(graph.edges[0].site, Site::at(0));
        assert_eq!(graph.stats.unresolved, 1);
        assert_eq!(graph.stats.language.get("def_without_node"), Some(&1));
        assert_eq!(breakdown(&graph).reasons.len(), 1);
        // The def is on the graph as the def it is, not as an empty one. Its context is `Finished`: `Incomplete` is for a cost limit (rule 10),
        // and this is a bug in a rule.
        assert_eq!(graph.defs[0].kind, DefKind::Function);
        assert_eq!(graph.contexts[0].status, Status::Finished);
    }

    /// Every kind of `Uncovered` reaches the line of a breakdown, in the order of `Uncovered::ALL`: a key that the line did not know used to be left out
    /// without a word.
    /// The two counters of H14 (D43): a signature handed over has no edge, and a kind of node an engine accessor does not handle is a missing answer. Each is said
    /// when above 0, in the words the label table gives, and not otherwise.
    #[test]
    fn the_breakdown_says_signatures_handed_over_and_kinds_the_engine_did_not_handle() {
        let mut graph_language = BTreeMap::new();
        graph_language.insert(walk::SIGNATURE_PASSED.to_owned(), 2);
        graph_language.insert(UNHANDLED_KEY.to_owned(), 1);
        let mut graph = Graph::default();
        graph.stats.language = graph_language;
        let said = breakdown(&graph).to_string();
        assert!(
            said.contains("signatures handed over, with no body to enter (counted, not drawn): 2"),
            "{said}"
        );
        assert!(
            said.contains(
                "a kind the engine's accessors do not handle, met where one was expected: 1"
            ),
            "{said}"
        );
        let quiet = breakdown(&Graph::default()).to_string();
        assert!(!quiet.contains("signatures handed over") && !quiet.contains("accessors do not"));
    }

    /// The `cuts in the graph` line says what stopped the request: the budget (the frontier), the solver's limits, both, or neither. "none" only when neither did.
    #[test]
    fn the_cuts_line_says_the_frontier_and_the_solvers_limits() {
        let line = |frontier: u64, solver: bool| {
            let mut graph = Graph::default();
            graph.stats.frontier = frontier;
            if solver {
                graph
                    .stats
                    .cuts
                    .insert(analyzer_core::graph::Cut::MaxContexts, 2);
            }
            let said = breakdown(&graph).to_string();
            said.lines().last().unwrap().to_owned()
        };
        assert_eq!(line(0, false), "  cuts in the graph: none");
        assert_eq!(
            line(3, false),
            "  cuts in the graph: the budget stopped at 3 (listed, not walked)"
        );
        assert_eq!(line(0, true), "  cuts in the graph: MaxContexts 2");
        assert_eq!(
            line(3, true),
            "  cuts in the graph: the budget stopped at 3 (listed, not walked); MaxContexts 2"
        );
    }

    #[test]
    fn the_breakdown_line_says_every_uncovered_kind() {
        // the line of `Display` that counts what no edge covers, and nothing else of the breakdown
        let line = |uncovered: BTreeMap<String, u64>| {
            Breakdown {
                uncovered,
                ..Breakdown::default()
            }
            .to_string()
            .lines()
            .find(|line| line.contains("not covered by an edge"))
            .expect("the line is there")
            .to_owned()
        };
        let key = |kind: Uncovered| {
            kind.counter()
                .strip_prefix("uncovered_")
                .unwrap()
                .to_owned()
        };
        assert_eq!(
            line(Uncovered::ALL.iter().map(|&kind| (key(kind), 1)).collect()),
            "  not covered by an edge (counted, not drawn): element access 1, bind 1, call/apply 1, class 1, destructured accessor 1, rest element 1, assignment destructuring 1, construction initializer sites 1, class component render 1, getter result calls 1, for-of destructuring 1"
        );
        for kind in Uncovered::ALL {
            assert_eq!(
                line([(key(kind), 2)].into_iter().collect()),
                format!(
                    "  not covered by an edge (counted, not drawn): {} 2",
                    kind.label()
                )
            );
        }
    }

    /// How each decorator site of a class resolves. No request draws a class body any more (a class is a construction, and its decorators are drawn where it is declared), so this walks
    /// it as a call, the way `Start::Call` of a class would, to keep what the resolver says about a decorator tested.
    #[test]
    fn the_sites_of_a_decorated_class_body_resolve_as_calls_with_a_second_call_for_a_factorys_result()
     {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/site-kinds");
        let project = Project::open(&root, Path::new("src/decorators.ts")).unwrap();
        let sem = &project.sem;
        let class = sem
            .entry("src/decorators.ts", "Decorated", 0, STYLE)
            .unwrap();
        let mut solver = Solver::new(TypeScript::new(sem, STYLE), Limits::default());
        let graph = solver.graph(&[(class, KeyId::OPEN)], &Cancel::new());
        let text = std::fs::read_to_string(root.join("src/decorators.ts")).unwrap();
        let name = |id: &StableDef| graph.def(id).unwrap().qname.clone();
        let from_the_class: Vec<String> = graph
            .edges
            .iter()
            .filter(|edge| name(&edge.from.func) == "Decorated")
            .map(|edge| {
                let def = graph.def(&edge.from.func).unwrap();
                let at = def.range.start;
                let callee = &text[(at + edge.site.start) as usize..(at + edge.site.end) as usize];
                let to = match &edge.to {
                    EdgeTo::Context(id, _) => format!("call {}", name(&id.func)),
                    EdgeTo::Unresolved(reason) => format!("unresolved {}", reason.as_str()),
                    other => panic!("{other:?}"),
                };
                format!("{callee} | {to}")
            })
            .collect();
        assert_eq!(
            from_the_class,
            [
                "plain | call plain",
                "declared | call declared",
                // `@declared()`: a function type, nothing to enter
                "declared() | unresolved decorator_result",
                "inlineFactory | call inlineFactory",
                // the arrow it returns is part of its body and no def
                "inlineFactory(1) | unresolved decorator_result",
                "onMethod | call onMethod",
                "namedFactory | call namedFactory",
                // it returns a function with a name, which the checker's signature finds
                "namedFactory(2) | call applyNamed",
                "parameterFactory | call parameterFactory",
                "parameterFactory(\"x\") | call onParameter",
                "onParameter | call onParameter",
            ]
        );
        // the class has no instance field, so every site of its body is one of the decorators
        assert_eq!(
            sem.call_sites(class, STYLE).unwrap().len(),
            from_the_class.len()
        );
    }

    /// A measurement on a real project, not a check. `TS_MEASURE_ROOT=<dir> TS_MEASURE_FILE=<a file of it> [TS_MEASURE_ENTRY=<qualname in that file>]
    /// [TS_MEASURE_LIST=<n>] cargo test -p typescript-analysis --lib measure_handed_over -- --ignored --nocapture`. With an entry it is that def's graph; without,
    /// every function, method and class of the project is an entry, so "not called" means "called by nothing in the project".
    #[test]
    #[ignore = "a measurement on a real project, driven by TS_MEASURE_ROOT and TS_MEASURE_FILE"]
    fn measure_handed_over() {
        let (Ok(root), Ok(file)) = (
            std::env::var("TS_MEASURE_ROOT"),
            std::env::var("TS_MEASURE_FILE"),
        ) else {
            eprintln!("set TS_MEASURE_ROOT and TS_MEASURE_FILE");
            return;
        };
        let project = Project::open(Path::new(&root), Path::new(&file)).unwrap();
        let sem = &project.sem;
        let lang = TypeScript::new(sem, STYLE);
        let funcs: Vec<_> = match std::env::var("TS_MEASURE_ENTRY") {
            Ok(qualname) => vec![sem.entry(&file, &qualname, 0, STYLE).unwrap()],
            Err(_) => sem.project_defs(STYLE),
        };
        // the starts a request makes: a class is a construction
        let entries: Vec<_> = funcs.into_iter().map(|f| start_of(&lang, f)).collect();
        let mut solver = Solver::new(lang, Limits::new(u32::MAX, None));
        let started = std::time::Instant::now();
        let mut graph = solver.graph_within(&entries, &Budget::default(), &Cancel::new());
        finish(&mut graph, solver.lang());
        eprintln!("entries {}, graph {:?}", entries.len(), started.elapsed());
        eprint!("{}", breakdown(&graph));
        let list: usize = std::env::var("TS_MEASURE_LIST")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        for (id, written) in handed_not_called(&graph, solver.lang())
            .into_iter()
            .take(list)
        {
            let what = if written { "written" } else { "named  " };
            match id {
                StableDef::Path { module, qname, nth } => {
                    eprintln!("{what} {module} {qname}#{nth}")
                }
                other => eprintln!("{what} {other:?}"),
            }
        }
    }

    /// The gate of TC1 step 2, on a real project, not a check (`docs/03-typescript/12-context-layer/05-tc1-the-body-as-data.md` §8). Same variables as
    /// `measure_handed_over` (no entry), and `TS_MEASURE_PART`, one per process so that its peak memory can be read from `/usr/bin/time -l`:
    /// `sweep` (the depth-1 graph of every project def in one request), `flows` (that request, then the table of every def, checked against `call_sites`),
    /// `cold` (a fresh project, only the tables). `cargo test --release -p typescript-analysis --lib measure_flow -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement on a real project, driven by TS_MEASURE_ROOT, TS_MEASURE_FILE and TS_MEASURE_PART"]
    fn measure_flow() {
        use std::time::Instant;

        let (Ok(root), Ok(file), Ok(part)) = (
            std::env::var("TS_MEASURE_ROOT"),
            std::env::var("TS_MEASURE_FILE"),
            std::env::var("TS_MEASURE_PART"),
        ) else {
            eprintln!(
                "set TS_MEASURE_ROOT, TS_MEASURE_FILE and TS_MEASURE_PART (sweep, flows or cold)"
            );
            return;
        };
        let project = Project::open(Path::new(&root), Path::new(&file)).unwrap();
        let sem = &project.sem;
        let defs = sem.project_defs(STYLE);

        // the tables of every def, each checked against the sites `call_sites` lists
        let tables = || -> (usize, usize, usize, usize, usize) {
            let (mut sites, mut arguments, mut anons, mut handed, mut handed_defs) =
                (0, 0, 0, 0, 0);
            for &func in &defs {
                let Some(flow) = sem.flow(sem.def_id(func), STYLE) else {
                    assert!(sem.call_sites(func, STYLE).is_none());
                    continue;
                };
                let spans: Vec<_> = flow.sites.iter().map(|site| site.span).collect();
                assert_eq!(Some(spans), sem.call_sites(func, STYLE));
                sites += flow.sites.len();
                arguments += flow
                    .sites
                    .iter()
                    .map(|site| site.args.as_ref().map_or(0, |args| args.len()))
                    .sum::<usize>();
                anons += flow.anons.len();
                // the table sees what D22 sees: the defs of `handed_over` are the defs of the table, and no other entry holds one
                fn holds_a_def(expr: &crate::flow::Expr) -> bool {
                    match expr {
                        crate::flow::Expr::Def(_) => true,
                        crate::flow::Expr::OneOf(members) => members.iter().any(holds_a_def),
                        _ => false,
                    }
                }
                let key =
                    |at: Option<crate::Span>, id: crate::flow::DefId| (at, id.file(), id.index());
                let mut wanted: Vec<_> = sem
                    .handed_over(func, STYLE)
                    .handed
                    .iter()
                    .map(|found| key(found.at, sem.def_id(found.func)))
                    .collect();
                let mut found: Vec<_> = flow
                    .handed
                    .iter()
                    .filter_map(|entry| match entry.value {
                        crate::flow::Expr::Def(id) => Some(key(entry.at, id)),
                        _ => None,
                    })
                    .collect();
                wanted.sort();
                found.sort();
                assert_eq!(found, wanted);
                for entry in &flow.handed {
                    assert!(
                        wanted.iter().any(|&(at, ..)| at == entry.at) || !holds_a_def(&entry.value)
                    );
                }
                handed += flow.handed.len();
                handed_defs += found.len();
            }
            (sites, arguments, anons, handed, handed_defs)
        };
        let sweep = || {
            let lang = TypeScript::new(sem, STYLE);
            let entries: Vec<_> = defs.iter().map(|&f| start_of(&lang, f)).collect();
            let mut solver = Solver::new(lang, Limits::new(u32::MAX, None));
            let started = Instant::now();
            let _graph = solver.graph_within(&entries, &Budget::new(Some(1), None), &Cancel::new());
            started.elapsed()
        };
        match part.as_str() {
            "sweep" => eprintln!("defs {}, graph {:?}", defs.len(), sweep()),
            "flows" => {
                let graph = sweep();
                let started = Instant::now();
                let (sites, arguments, anons, handed, handed_defs) = tables();
                eprintln!(
                    "defs {}, graph {graph:?}, flows {:?}, sites {sites}, arguments {arguments}, anonymous functions {anons}, hand-overs {handed}, of them defs {handed_defs}",
                    defs.len(),
                    started.elapsed()
                );
            }
            "cold" => {
                let started = Instant::now();
                let (sites, arguments, anons, handed, handed_defs) = tables();
                eprintln!(
                    "defs {}, flows {:?}, sites {sites}, arguments {arguments}, anonymous functions {anons}, hand-overs {handed}, of them defs {handed_defs}",
                    defs.len(),
                    started.elapsed()
                );
            }
            other => eprintln!("TS_MEASURE_PART is sweep, flows or cold, not {other}"),
        }
    }

    /// A measurement on a real project, not a check: the two steps of a request that a cancel cannot stop (`docs/03-typescript/07-ts5-driver-needs.md` §4). Listing a
    /// body's sites happens before the walk looks at the cancel for the first time, and one site's resolution happens between two looks. Same variables as
    /// `measure_handed_over` (the entry is not used), `cargo test --release -p typescript-analysis --lib measure_uninterruptible_steps -- --ignored --nocapture`.
    /// Cold: a project opened afresh, every def asked once, in the order of `project_defs`, so the first def of each file pays for that file's outline.
    #[test]
    #[ignore = "a measurement on a real project, driven by TS_MEASURE_ROOT and TS_MEASURE_FILE"]
    fn measure_uninterruptible_steps() {
        use std::time::{Duration, Instant};

        let (Ok(root), Ok(file)) = (
            std::env::var("TS_MEASURE_ROOT"),
            std::env::var("TS_MEASURE_FILE"),
        ) else {
            eprintln!("set TS_MEASURE_ROOT and TS_MEASURE_FILE");
            return;
        };
        fn median(times: &mut [Duration]) -> Duration {
            times.sort();
            times.get(times.len() / 2).copied().unwrap_or_default()
        }
        let project = Project::open(Path::new(&root), Path::new(&file)).unwrap();
        let sem = &project.sem;
        let defs = sem.project_defs(STYLE);

        // listing the sites of each body
        let mut listing: Vec<(Duration, usize, usize)> = Vec::new();
        for (index, func) in defs.iter().enumerate() {
            let started = Instant::now();
            let sites = sem.call_sites(*func, STYLE).map_or(0, |sites| sites.len());
            listing.push((started.elapsed(), sites, index));
        }
        let mut times: Vec<Duration> = listing.iter().map(|(time, ..)| *time).collect();
        let (slowest, sites, slowest_at) = *listing.iter().max().unwrap();
        let name = |index: usize| {
            let info = sem.describe(defs[index], STYLE);
            format!("{} `{}`", info.file, info.qualname)
        };
        eprintln!(
            "listing sites, {} defs: max {slowest:?} ({sites} sites, {}), median {:?}",
            defs.len(),
            name(slowest_at),
            median(&mut times)
        );
        // the first def asked of a file pays for the file's outline, which is not the listing
        let mut seen_files = HashSet::new();
        let first_of_file: Vec<bool> = defs
            .iter()
            .map(|func| seen_files.insert(sem.describe(*func, STYLE).file))
            .collect();
        let max_of = |first: bool| {
            listing
                .iter()
                .filter(|(_, _, index)| first_of_file[*index] == first)
                .max()
                .copied()
        };
        for (first, label) in [
            (true, "first def of its file"),
            (false, "not the first of its file"),
        ] {
            if let Some((time, sites, index)) = max_of(first) {
                eprintln!(
                    "    max, {label}: {time:?} ({sites} sites, {})",
                    name(index)
                );
            }
        }
        let mut by_time = listing.clone();
        by_time.sort_by(|a, b| b.cmp(a));
        for (time, sites, index) in by_time.iter().take(5) {
            eprintln!("    {time:?}  {sites} sites  {}", name(*index));
        }

        // resolving each site of each body, after the listing, in the same process
        let mut resolution: Vec<(Duration, usize, usize)> = Vec::new();
        for (index, func) in defs.iter().enumerate() {
            let count = sem.call_sites(*func, STYLE).map_or(0, |sites| sites.len());
            for site in 0..count {
                let started = Instant::now();
                let _ = sem.callee_with_facts(*func, site, STYLE);
                resolution.push((started.elapsed(), index, site));
            }
        }
        let mut times: Vec<Duration> = resolution.iter().map(|(time, ..)| *time).collect();
        let (time, index, site) = *resolution.iter().max().unwrap();
        eprintln!(
            "resolving one site, {} sites after the listing: max {time:?} (site {site} of {}), median {:?}",
            resolution.len(),
            name(index),
            median(&mut times)
        );
        let mut the_def: Vec<Duration> = resolution
            .iter()
            .filter(|(_, at, _)| *at == slowest_at)
            .map(|(time, ..)| *time)
            .collect();
        eprintln!(
            "    the def with the slowest listing: its slowest site {:?}, median {:?}",
            the_def.iter().max().copied().unwrap_or_default(),
            median(&mut the_def)
        );

        // that def again on a project nothing has asked anything of: its sites listed, then each resolved once
        let fresh = Project::open(Path::new(&root), Path::new(&file)).unwrap();
        let func = fresh.sem.project_defs(STYLE)[slowest_at];
        let count = fresh.sem.call_sites(func, STYLE).map_or(0, |s| s.len());
        let mut cold: Vec<Duration> = (0..count)
            .map(|site| {
                let started = Instant::now();
                let _ = fresh.sem.callee_with_facts(func, site, STYLE);
                started.elapsed()
            })
            .collect();
        eprintln!(
            "    and on a fresh project, only that def asked: its slowest site {:?}, median {:?}, {count} sites",
            cold.iter().max().copied().unwrap_or_default(),
            median(&mut cold)
        );
    }
}

#[cfg(test)]
mod keyed;
