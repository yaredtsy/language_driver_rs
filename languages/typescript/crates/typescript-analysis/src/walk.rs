//! One body, read once, in the solver's terms. `sem` reads the tree (it is the only file that touches tsrs nodes) and hands back plain data; this file
//! puts it where the core wants it: the sites of a def relative to its start, and for each site the targets, through `resolve(site, env)` in the final
//! form it has on the first day (`docs/02-tree-rules/03-the-seam.md` §3).

use std::cell::RefCell;
use std::ops::Deref;
use std::sync::Arc;

use analyzer_core::graph::{Cut, External, Reason, Site, StableDef};
use analyzer_core::outline::DefKind;
use analyzer_core::solve::{Ask, Cancel, SiteCalls, Summary, Target};
use rustc_hash::FxHashMap;
use typescript_syntax::MarkerStyle;

use crate::calls::{Counts, Ret, TypeScript};
use crate::caps::Caps;
use crate::env::{Env, VARIABLE_ADDED_TO_ENGINE, VARIABLE_ASSIGNED_MORE_THAN_ONCE};
use crate::eval::{CallTarget, World, eval, member, or_static_class};
use crate::flow::{DefId, Expr, FieldFunctions, FieldRead, Flow, FlowKind, MemberOf, Slot, VarId};
use crate::key::{Key, KeyData, KeyId, bind};
use crate::nested::{CaptureList, ObjectData};
use crate::sem::{
    Fits, Func, FunctionOrigin, Init, Resolved, Sem, UNHANDLED_KEY, Uncovered, Why, counted,
};
use crate::trust::Trust;
use crate::value::{Captures, ObjectId, One, Value};

/// One walk and what its evaluations need: the language, the solver's handle for the values of other contexts (`ask`), and the targets of this body's sites,
/// each resolved once and kept (TC6 step 4, `10-tc6` §4). It is the `World` the walk evaluates in; every question that is not about a call it hands to the
/// language.
///
/// > 🦀 `Deref` makes a `&Walking` usable where a `&TypeScript` is wanted, and its methods callable on it, so the functions of this file that only read the
/// > language keep working; the ones that **evaluate** take a `&Walking`, because `eval` asks the world about calls and only this world can answer.
pub(crate) struct Walking<'a, 'p> {
    lang: &'a TypeScript<'p>,
    ask: &'a dyn Ask<TypeScript<'p>>,
    func: Func<'p>,
    def: DefId,
    /// Whether this is the breadth-first loop's walk (depth 0, nothing running above it): every value it asks of the solver is final (`09-return-values` §5,
    /// "a group exists only while a breadth-first step is running"), so "nothing yet" there is a function that never returns a value of its own: data.
    top: bool,
    /// The sites resolved, by index; looked up, never iterated (rule 9).
    sites: RefCell<FxHashMap<usize, SiteSlot<'p>>>,
}

/// What a walk keeps of one site.
enum SiteSlot<'p> {
    /// Being resolved now: asked again from inside its own resolution, it reads as "nothing yet" (`eval::call_value`).
    Resolving,
    /// Resolved with the final values of the body. `targets` is taken, once, by the loop of `body_of` that puts them in the summary.
    Done {
        calls: Arc<[CallTarget]>,
        targets: Option<Vec<Target<TypeScript<'p>>>>,
        emptied: bool,
    },
}

impl<'p> Deref for Walking<'_, 'p> {
    type Target = TypeScript<'p>;

    fn deref(&self) -> &TypeScript<'p> {
        self.lang
    }
}

impl<'a, 'p> Walking<'a, 'p> {
    pub(crate) fn new(
        lang: &'a TypeScript<'p>,
        ask: &'a dyn Ask<TypeScript<'p>>,
        func: Func<'p>,
    ) -> Self {
        Walking {
            lang,
            ask,
            func,
            def: lang.sem.def_id(func),
            // `walk` has pushed this walk's counts: one is the loop's own walk, more is a walk made for a value
            top: lang.walking_depth() <= 1,
            sites: RefCell::default(),
        }
    }

    /// What `eval` needs of a site, in its own terms.
    fn calls_of(&self, targets: &[Target<TypeScript<'p>>]) -> Arc<[CallTarget]> {
        targets
            .iter()
            .map(|target| match target {
                Target::Call(func, key) => CallTarget::Call(self.lang.sem.def_id(*func), *key),
                Target::Construct { class, .. } => {
                    CallTarget::Construct(self.lang.sem.def_id(*class))
                }
                _ => CallTarget::Unknown,
            })
            .collect()
    }

    /// The targets of site `index` and whether the layer emptied it: resolved now unless a read of a call already did, then taken (once). Without an env (the
    /// layer is off) nothing is kept: a site is resolved where the loop meets it, as before.
    fn take_site(&self, env: Option<&Env>, index: usize) -> (Vec<Target<TypeScript<'p>>>, bool) {
        let Some(env) = env else {
            return resolve(self, self.func, index, None);
        };
        let _ = self.call_targets(env, index);
        match self.sites.borrow_mut().get_mut(&index) {
            Some(SiteSlot::Done {
                targets, emptied, ..
            }) => (targets.take().unwrap_or_default(), *emptied),
            _ => (Vec::new(), false),
        }
    }
}

impl World for Walking<'_, '_> {
    fn flow(&self, def: DefId) -> Option<Arc<Flow>> {
        World::flow(self.lang, def)
    }

    fn around(&self, def: DefId) -> Option<DefId> {
        World::around(self.lang, def)
    }

    fn widened(&self) {
        World::widened(self.lang)
    }

    fn knows(&self, caps: Caps) -> bool {
        World::knows(self.lang, caps)
    }

    fn note(&self, key: &'static str) {
        World::note(self.lang, key)
    }

    fn needs(&self, def: DefId) -> Arc<[VarId]> {
        World::needs(self.lang, def)
    }

    fn needs_known(&self, def: DefId) -> Option<Arc<[VarId]>> {
        World::needs_known(self.lang, def)
    }

    fn relevant(&self, def: DefId) -> Arc<[bool]> {
        World::relevant(self.lang, def)
    }

    fn trust(&self, var: VarId) -> Trust {
        World::trust(self.lang, var)
    }

    fn trust_known(&self, var: VarId) -> Option<Trust> {
        World::trust_known(self.lang, var)
    }

    fn capture(&self, list: Vec<(VarId, Value)>) -> (Option<Captures>, u32) {
        World::capture(self.lang, list)
    }

    fn captured(&self, captures: Captures) -> CaptureList {
        World::captured(self.lang, captures)
    }

    fn object(&self, members: Vec<(Box<str>, Value)>, complete: bool) -> (Option<ObjectId>, u32) {
        World::object(self.lang, members, complete)
    }

    fn object_data(&self, id: ObjectId) -> ObjectData {
        World::object_data(self.lang, id)
    }

    /// Behind `Caps::FILES` (with `RETURNS`; step 6, off by default, D93): a variable of a file is asked of that file's context through the handle (`10-tc6`
    /// §5): the row of the variable in what `(file, open key)` returns, final or the value so far inside a cycle. Nothing of a file's env is kept across walks
    /// (`09-return-values` §6.1). Otherwise, the env the language keeps for the request (`TypeScript::module_value`).
    fn module_value(&self, var: VarId) -> Value {
        if !self.lang.asks_files() {
            return World::module_value(self.lang, var);
        }
        let Some(row) = World::flow(self.lang, var.def).and_then(|flow| flow.var_index(var.at))
        else {
            return Value::unknown();
        };
        let Some(func) = self.lang.sem.func(var.def) else {
            return Value::unknown();
        };
        #[cfg(feature = "__testing")]
        let before = crate::probe::walks();
        let answer = self.ask.returns(func, &KeyId::OPEN);
        #[cfg(feature = "__testing")]
        crate::probe::asked(before, var.def, KeyId::OPEN);
        match answer {
            None => Value::unknown(),
            // as `returns`: a row nobody ever wrote is data once the answer is final
            Some(ret) => match ret.row(row) {
                value if self.top && value.is_nothing() => Value::data(),
                value => value,
            },
        }
    }

    /// Only when files are asked (`Caps::FILES`, step 6, off by default, D93).
    fn files_read_files(&self) -> bool {
        self.lang.asks_files()
    }

    fn member(&self, class: DefId, name: &str) -> MemberOf {
        World::member(self.lang, class, name)
    }

    fn bases(&self, class: DefId) -> Arc<[DefId]> {
        World::bases(self.lang, class)
    }

    fn field_functions(&self, class: DefId, name: &str) -> Option<Arc<FieldFunctions>> {
        World::field_functions(self.lang, class, name)
    }

    fn static_class_at(
        &self,
        def: DefId,
        site_index: usize,
        slot: Slot,
        value: &Expr,
    ) -> Option<DefId> {
        World::static_class_at(self.lang, def, site_index, slot, value)
    }

    /// The solver's answer for the context `(def, key)`: final, or the value so far inside a cycle. Unknown when it was cut (the solver marks this walk's
    /// summary as having read a cut).
    fn returns(&self, def: DefId, key: KeyId) -> Value {
        let Some(func) = self.lang.sem.func(def) else {
            return Value::unknown();
        };
        // the checker is a single handle that is never held across a call out of `sem` (`Sem::checker`, H1): a walk the solver starts from here may take it
        debug_assert!(
            !self.lang.sem.checker_is_held(),
            "a value was asked of the solver while this walk held the checker handle"
        );
        #[cfg(feature = "__testing")]
        let before = crate::probe::walks();
        let answer = self.ask.returns(func, &key);
        #[cfg(feature = "__testing")]
        crate::probe::asked(before, def, key);
        match answer {
            None => Value::unknown(),
            // the one place a final "nothing yet" becomes data: a context that only returns its own result gives no value, and every reader of a final value
            // reads it as data (a member of it is unknown, as a string's). Inside a cycle (`top` false) it stays "nothing yet" for the rounds.
            Some(ret) => match ret.value() {
                value if self.top && value.is_nothing() => Value::data(),
                value => value,
            },
        }
    }

    /// The targets of site `site` of this walk's body, resolved once and kept.
    ///
    /// **While `eval::solve` is running on `env`** a site is resolved from the round's partial values and **nothing is kept**: what the round reads may grow,
    /// and the counts and the emptied sites are the final resolution's to say (a scratch `Counts` takes what this resolution counts). Once the variables are
    /// solved the resolution is final and kept, so `f()()` and a site read from several expressions cost one resolution each.
    fn call_targets(&self, env: &Env, site: usize) -> Option<Arc<[CallTarget]>> {
        if env.def != self.def {
            // not this walk's body: nothing here to resolve
            return Some(Arc::from([CallTarget::Unknown]));
        }
        match self.sites.borrow().get(&site) {
            Some(SiteSlot::Done { calls, .. }) => return Some(Arc::clone(calls)),
            Some(SiteSlot::Resolving) if !env.solving.get() => return None,
            _ => {}
        }
        if env.solving.get() {
            self.lang.walking_push_scratch();
            let (targets, _) = resolve(self, self.func, site, Some(env));
            self.lang.walking_pop_scratch();
            return Some(self.calls_of(&targets));
        }
        self.sites.borrow_mut().insert(site, SiteSlot::Resolving);
        let (targets, emptied) = resolve(self, self.func, site, Some(env));
        let calls = self.calls_of(&targets);
        self.sites.borrow_mut().insert(
            site,
            SiteSlot::Done {
                calls: Arc::clone(&calls),
                targets: Some(targets),
                emptied,
            },
        );
        Some(calls)
    }
}

/// The reason of an `Unresolved` edge, and the key of its counter in `Stats.language`, for a def whose node is missing from the program's tree: a bug
/// in one of the two parses, which must show on the graph and not as a body with no calls.
const DEF_WITHOUT_NODE: &str = "def_without_node";

/// The keys of the counters, in `Stats.language`, for a construction whose `init` is none **because the chain of base classes could not be followed**
/// and not because no class on it has a constructor. They are not reasons of an `Unresolved` edge (the construction is known, and so is its class), so
/// they are counted apart and `Breakdown` lists them as notes.
pub(crate) const INHERITED_EXTERNAL: &str = "inherited_constructor_external";
pub(crate) const INHERITED_UNKNOWN: &str = "inherited_constructor_unknown";

/// The key of the counter, in `Stats.language`, for a place where a body hands over a signature that has no body (`use(w.write)` with `w` an interface): no
/// edge, nothing to enter (D43). The key Rust uses for the same thing (D44).
pub(crate) const SIGNATURE_PASSED: &str = "signature_passed";

/// The key of the counter, in `Stats.language`, for a call into a source file outside the root (D33): an `External` edge for a body that was there to walk.
pub(crate) const OUTSIDE_ROOT: &str = "outside_root";

/// The key of the counter, in `Stats.language`, for a call whose callee, in a context, is only `undefined` (a parameter nobody passed): no edge is drawn,
/// and the counter says that is why the site has none (rule 8).
pub(crate) const CALLEE_UNDEFINED: &str = "callee_undefined";

/// The key of the counter, in `Stats.language`, for a call `r.m()` whose receiver holds an instance of a project class, where `m` is declared by a library (a base
/// class from a package): the instance's own class gives no function for it, so the engine's answer stays (TC5 step 2). Counted here and not in `eval`: a note of
/// `eval` counts each evaluation, this counts each site.
pub(crate) const INSTANCE_MEMBER_EXTERNAL: &str = "instance_member_external";

/// The key of the counter, in `Stats.language`, for a call `r.m()` whose engine answer the layer replaced: the engine names the method the static type of `r`
/// declares, the value of `r` is complete and holds only instances, and their classes' own `m` is that method's override (TC5 step 3). The one place the layer
/// removes an engine edge on purpose; `TypeScript::note_replaced` lists the site.
pub(crate) const INSTANCE_DISPATCH_REPLACED: &str = "instance_dispatch_replaced";

/// The key of the counter, in `Stats.language`, for a call `r.m()` whose engine answer the layer cut because it names a class field's initializer, or a method a
/// field stands over, that the object does not hold: the class's constructors replaced it (TC5 step 4c-3, D75). Once per site per walk, in place of
/// `INSTANCE_DISPATCH_REPLACED` where a field is among the receiver's members; `TypeScript::note_replaced` lists the site with `field` set.
pub(crate) const FIELD_REPLACED: &str = "field_replaced";

/// The key of the counter, in `Stats.language`, for a function the layer drew at the call of a value (`06-tc2` §10, step 5c) that the checker says does **not** fit
/// the callee's type, where no type parameter is in scope. On a project that compiles it must be 0: one there is a bug of the layer (a wrong binding). The
/// engine's answer for the site stays beside the edge, so a wrong edge never stands alone.
pub(crate) const VALUE_TYPE_MISMATCH: &str = "value_type_mismatch";

/// The key of the counter, in `Stats.language`, for a function the layer drew at the call of a value that the checker could not check: inside generic code a
/// correct function is not assignable to a type that names a type parameter, so there the layer is believed. The share the tripwire cannot see.
pub(crate) const VALUE_TYPE_UNCHECKED: &str = "value_type_unchecked";

/// The key of the counter, in `Stats.language`, for a def of the graph whose marker another def of its file owns (D34): named by where it is, counted once.
pub(crate) const DUPLICATE_MARKER: &str = "duplicate_marker";

/// The keys of the counters, in `Stats.language`, for the defs of a walked body that are handed over (written inside an expression, or named) and that no
/// edge of the graph reaches. Counted by `call_graph` once the edges are known; a count and nothing else: no edge and no node is added for them.
pub(crate) const WRITTEN_NOT_CALLED: &str = "def_written_not_called";
pub(crate) const NAMED_NOT_CALLED: &str = "def_named_not_called";

/// The key of the counter, in `Stats.language`, for a call of a function a library made (`setOpen` from `useState`, D56): drawn as an `External` named after the
/// call that made it, and counted beside the edge so how it is drawn is decided in one place (`target`).
pub(crate) const LIBRARY_MADE: &str = "library_made_function";
/// A call of a name whose wrapped def has a wrapping call that is not the holder's whole value (`.bind(null)` after it, a call of its result): `Stats.language`,
/// said only when above 0 (`docs/03-typescript/14-stubs/07-w2-links-by-name.md` §2.2). The site keeps the answer it had.
pub(crate) const WRAPPED_NOT_OUTERMOST: &str = "wrapped_call_not_outermost";

/// Read `f`'s body once: its sites, each with its targets. The solver does the recursion. Says (`engine_kind_unhandled`) how many nodes of a kind the engine's
/// accessors do not handle were met where one was expected: while reading the body, and while resolving what it calls and hands over.
pub(crate) fn body<'p>(
    lang: &Walking<'_, 'p>,
    f: Func<'p>,
    env: Option<&Env>,
    cancel: &Cancel,
) -> Summary<TypeScript<'p>> {
    let (summary, unhandled) = counted(|| body_of(lang, f, env, cancel));
    lang.note_body_n(
        UNHANDLED_KEY,
        unhandled + lang.sem.unhandled_in_body(f, lang.style),
    );
    summary
}

fn body_of<'p>(
    lang: &Walking<'_, 'p>,
    f: Func<'p>,
    env: Option<&Env>,
    cancel: &Cancel,
) -> Summary<TypeScript<'p>> {
    let Some(sites) = sites(lang.sem, f, lang.style) else {
        // Not an empty body: one edge at the def's first byte, so the def shows on the graph and the count is what the edges say (rule 8). The
        // context stays `Finished`: `Status::Incomplete` is for a cost limit (rule 10), and this is a bug in a rule, not a cost.
        return Summary::new(
            vec![SiteCalls::new(
                Site::at(0),
                vec![Target::Unresolved(Reason::new(DEF_WITHOUT_NODE))],
            )],
            Ret::Func(Value::unknown()),
            Counts::none(),
        );
    };
    let mut found = Vec::with_capacity(sites.len());
    for (index, site) in sites.into_iter().enumerate() {
        if cancel.is_cancelled() {
            return Summary::new(found, Ret::Func(Value::unknown()), Counts::none())
                .with_cut(cancel.reason().unwrap_or(Cut::Cancelled));
        }
        let (targets, emptied) = lang.take_site(env, index);
        if emptied {
            lang.note_emptied(f, site);
        }
        found.push(SiteCalls::new(site, targets));
    }
    // What the body hands over is a site too (D22): the def's context, at the name, marked passed. It is walked like a call, so what it calls is in the
    // graph, and the edge says it is not one. Placed among the calls by where the name is.
    let hand_overs = lang.handed_over(f);
    let start = lang.sem.range_of(f, lang.style).start;
    for held in &hand_overs.handed {
        if let Some(at) = held.at {
            // a hand-over passes what the def captures, as this body has it (`07-tc3` §4); without an env, or with `CAPTURES` off, it passes nothing
            let key = match env {
                Some(env) if lang.knows(Caps::CAPTURES) => {
                    let captured = captured_of(lang, env, lang.sem.def_id(held.func));
                    lang.intern_key(KeyData {
                        params: Box::new([]),
                        captured,
                        this: Value::unknown(),
                    })
                }
                _ => KeyId::OPEN,
            };
            found.push(SiteCalls::passed(
                Site::new(at.start.saturating_sub(start), at.end.saturating_sub(start)),
                vec![Target::Call(held.func, key)],
            ));
        }
    }
    found.sort_by_key(|calls| (calls.site.start, calls.site.end));
    lang.note_handed_over(&hand_overs.handed);
    lang.note_uncovered(&hand_overs.uncovered);
    lang.note_body_n(SIGNATURE_PASSED, hand_overs.signatures_passed);
    Summary::new(found, Ret::Func(Value::unknown()), Counts::none())
}

/// What the site at `site_index` of `f` can reach. In its final form already: the engine answers first, always; then, when the layer knows `PARAMS`, it
/// may speak (`resolve_from_env`): where the engine's answer is a value (a function-typed parameter, an untyped one) and the layer knows which functions
/// the value holds, those functions are the targets. Each call into project code then carries the key its arguments make (`key_of`), made here and
/// nowhere else. The `bool` is `true` only when the layer spoke and left the site with no edge because its callee holds only `undefined`
/// (`Spoken::emptied`): `body_of` lists such a site (`TypeScript::note_emptied`).
fn resolve<'p>(
    lang: &Walking<'_, 'p>,
    f: Func<'p>,
    site_index: usize,
    env: Option<&Env>,
) -> (Vec<Target<TypeScript<'p>>>, bool) {
    let answer = lang.callee_with_facts(f, site_index);
    let (found, facts) = (&answer.0, answer.1);
    if facts.getter_result {
        lang.note_uncovered(&[Uncovered::GetterResultCall]);
    }
    for _ in 0..facts.outside_root {
        lang.note_body(OUTSIDE_ROOT);
    }
    if facts.wrapped_not_outermost {
        lang.note_body(WRAPPED_NOT_OUTERMOST);
    }
    // the ceiling of step 2b: a site that reads a variable with more than one source
    if let Some(env) = env
        && lang.knows(Caps::LOCALS)
        && site_reads_many_sources(env, site_index)
    {
        lang.note_walk(VARIABLE_ASSIGNED_MORE_THAN_ONCE);
    }
    let spoken = match env {
        Some(env) if lang.knows(Caps::PARAMS) => {
            resolve_from_env(lang, env, f, site_index, found, facts.jsx)
        }
        _ => None,
    };
    // The split of `function_typed_value` by where the function comes from: one note for each such edge **that is drawn**, so the four add up to the
    // total. When the layer replaced an open entry by the functions it holds, the entry is not an edge and is not counted.
    let (targets, open_drawn, emptied) = match spoken {
        Some(answer) => (answer.targets, answer.open_drawn, answer.emptied),
        None => (
            found
                .iter()
                .cloned()
                .map(|resolved| (target(lang, resolved, facts.jsx), None))
                .collect(),
            true,
            false,
        ),
    };
    if open_drawn && let Some(origin) = facts.function_typed {
        for _ in found
            .iter()
            .filter(|resolved| **resolved == Resolved::Unknown(Why::FunctionTypedValue))
        {
            lang.note_walk(origin.counter());
        }
    }
    let targets = match env {
        Some(env) if lang.knows(Caps::PARAMS) => targets
            .into_iter()
            .map(|(target, captures)| keyed(lang, env, site_index, target, captures))
            .collect(),
        _ => targets.into_iter().map(|(target, _)| target).collect(),
    };
    (targets, emptied)
}

/// `target` with the key its call passes (`06-tc2` §5): a call, and the constructor a construction runs, get `key_of`; anything else is as it was. `captures` is
/// the list a closure member carried to a call (`members`); a construction never has one.
fn keyed<'p>(
    lang: &Walking<'_, 'p>,
    env: &Env,
    site_index: usize,
    target: Target<TypeScript<'p>>,
    captures: Option<Captures>,
) -> Target<TypeScript<'p>> {
    let _origin = crate::probe::scope("key");
    match target {
        Target::Call(func, _) => {
            let this = this_of_target(lang, env, site_index, func);
            Target::Call(func, key_of(lang, env, site_index, func, captures, this))
        }
        // a construction's `this` is the instance it makes (TC5 step 4b); a `super(…)` runs the base constructor on the caller's own `this`, as JavaScript does
        Target::Construct {
            class,
            init: Some((init, _)),
        } => {
            let this = construction_this(lang, env, site_index, class);
            Target::Construct {
                class,
                init: Some((init, key_of(lang, env, site_index, init, None, this))),
            }
        }
        other => other,
    }
}

/// The `this` of the constructor a construction at `site_index` runs (TC5 step 4b, `09-tc5` §9): at a `super(…)` the caller's own `this`; at any other site the
/// instance of `class`. Unknown unless the layer knows `INSTANCES`.
fn construction_this<'p>(
    lang: &Walking<'_, 'p>,
    env: &Env,
    site_index: usize,
    class: Func<'p>,
) -> Value {
    let _origin = crate::probe::scope("key");
    if !lang.knows(Caps::INSTANCES) {
        return Value::unknown();
    }
    let is_super = env
        .flow
        .sites
        .get(site_index)
        .is_some_and(|site| site.kind == FlowKind::Super);
    if is_super {
        eval(lang, env, &Expr::This(env.def))
    } else {
        Value::of([One::Instance(lang.sem.def_id(class))], false)
    }
}

/// What a call or a hand-over of `callee` from this body passes for the variables of the functions around it (`07-tc3` §4): what evaluating `Expr::Def(callee)`
/// here says it captures (sound: a variable this env does not have is unknown, and dropped). Empty for a def that captures nothing, and when the layer does
/// not know `CAPTURES`.
fn captured_of(lang: &Walking<'_, '_>, env: &Env, callee: DefId) -> Box<[(VarId, Value)]> {
    let _origin = crate::probe::scope("key");
    if !lang.knows(Caps::CAPTURES) {
        return Box::new([]);
    }
    eval(lang, env, &Expr::Def(callee))
        .known()
        .iter()
        .find_map(|one| match one {
            One::Closure(def, captures) if *def == callee => Some(World::captured(lang, *captures)),
            _ => None,
        })
        .unwrap_or_default()
}

/// The `this` a call of `callee` at the site `site_index` has (TC5 step 4, `09-tc5` §9): the receiver's value, cut to what can be `this` **for this callee**.
/// Unknown unless the layer knows `INSTANCES` and the site is a property call (`r.m()`: `Site::receiver`).
///
/// With `v` the value of `r` in this body: when `v` has a known member, each `Instance(c)` whose class gives `callee` as `m` (`World::member`), and each `Object`
/// whose member `m` holds `callee` (a `Fn` or a `Closure` of it), open if `v` is. The receiver is a set, and a call goes to one callee: an instance whose
/// `m` is another function is not this callee's `this`. When `v` has no known member, the receiver's static class `c` (`Receiver::class`), when its `m` is
/// `callee`: `{Instance(c)}`. Anything else is unknown, and so is a known receiver of which nothing is kept: what runs that method's body there is not known.
fn this_of_target<'p>(
    lang: &Walking<'_, 'p>,
    env: &Env,
    site_index: usize,
    callee: Func<'p>,
) -> Value {
    let _origin = crate::probe::scope("key");
    if !lang.knows(Caps::INSTANCES) {
        return Value::unknown();
    }
    let Some(receiver) = env
        .flow
        .sites
        .get(site_index)
        .and_then(|site| site.receiver.as_ref())
    else {
        return Value::unknown();
    };
    let v = eval(lang, env, &receiver.expr);
    let id = lang.sem.def_id(callee);
    if !v.known().is_empty() {
        let holds = |value: &Value| {
            value
                .known()
                .iter()
                .any(|one| matches!(one, One::Fn(def) | One::Closure(def, _) if *def == id))
        };
        let kept = v.known().iter().copied().filter(|one| match one {
            One::Instance(class) => gives(lang, *class, &receiver.name, id),
            One::Object(_) => holds(&member(lang, &Value::of([*one], false), &receiver.name)),
            _ => false,
        });
        let kept = Value::of(kept, v.is_open());
        // nothing kept: what runs that method's body there is not known
        return if kept.known().is_empty() {
            Value::unknown()
        } else {
            kept
        };
    }
    // nothing is known of the receiver: its static class is asked now (TC5 step 6b), and only here
    match World::static_class_at(lang, env.def, site_index, Slot::Receiver, &receiver.expr) {
        Some(class) if gives(lang, class, &receiver.name, id) => {
            Value::of([One::Instance(class)], false)
        }
        _ => Value::unknown(),
    }
}

/// Whether `name` on an instance of `class` can be `callee` (`this_of_target`): the method that is it, or a field whose functions (`all` of them: the call may
/// run at any point of a construction) hold it (TC5 step 4c).
fn gives(lang: &TypeScript<'_>, class: DefId, name: &str, callee: DefId) -> bool {
    match World::member(lang, class, name) {
        MemberOf::Def(def) => def == callee,
        MemberOf::Field(_) => {
            World::field_functions(lang, class, name).is_some_and(|held| held.all.contains(&callee))
        }
        MemberOf::Signature | MemberOf::External | MemberOf::Nothing => false,
    }
}

/// The key the site at `site_index` passes to `callee`: its arguments, evaluated in this body's env, bound to the callee's parameters (`key::bind`), and what
/// the callee captures: `captures` when a closure member carried the list, else what this body says (`captured_of`). The open key when the callee has no table,
/// or when the site's arguments were not read (`args: None`: a tagged template, a decorator, an accessor) and nothing is captured. A JSX element's one
/// argument is `Unknown` until TC4, so it passes the open key with no rule of its own.
fn key_of<'p>(
    lang: &Walking<'_, 'p>,
    env: &Env,
    site_index: usize,
    callee: Func<'p>,
    captures: Option<Captures>,
    this: Value,
) -> KeyId {
    let _origin = crate::probe::scope("key");
    let args = env
        .flow
        .sites
        .get(site_index)
        .and_then(|site| site.args.as_deref());
    let id = lang.sem.def_id(callee);
    let Some(flow) = World::flow(lang, id) else {
        return KeyId::OPEN;
    };
    let captured = match captures {
        Some(captures) => World::captured(lang, captures),
        None => captured_of(lang, env, id),
    };
    // with the bit off every parameter counts, as before, and `this` too (a slice of `true`, never an empty one standing for "all"); the last flag is `this`
    let relevant: Arc<[bool]> = if lang.knows(Caps::RELEVANCE) {
        World::relevant(lang, id)
    } else {
        vec![true; flow.params.len() + 1].into()
    };
    let params = match args {
        Some(args) => {
            let data = bind(&flow.params, args, &relevant, |index, arg| {
                // the type of an argument is asked only when its value is exactly unknown (TC5 step 6b)
                or_static_class(lang, eval(lang, env, &arg.value), || {
                    World::static_class_at(lang, env.def, site_index, Slot::Arg(index), &arg.value)
                })
            });
            #[cfg(test)]
            let data = lang.measured(id, data);
            data.params
        }
        None => Box::new([]),
    };
    let this = if relevant.get(flow.params.len()).copied().unwrap_or(false) {
        this
    } else {
        Value::unknown()
    };
    lang.intern_key(KeyData {
        params,
        captured,
        this,
    })
}

/// What the layer says a site calls: the targets, and whether the engine's open entries are among them (so `resolve` counts them).
struct Spoken<'p> {
    targets: Vec<Targeted<'p>>,
    open_drawn: bool,
    /// The layer left the site with no edge because the callee holds only `undefined` (`Members::saw_undefined` and no target): the one way the layer turns
    /// an engine answer into no edge.
    emptied: bool,
}

/// A target and the capture list a closure member carried to it (`members`); `None` for every other target.
type Targeted<'p> = (Target<TypeScript<'p>>, Option<Captures>);

/// Whether the callee is the result of a call, or a member of one (`ident(handler)()`, `pick().write()`): its value is what the callee returns (TC6).
fn is_call_result(callee: &Expr) -> bool {
    match callee {
        Expr::Call(_) => true,
        Expr::Member(inner, _) => is_call_result(inner),
        _ => false,
    }
}

/// Whether the engine's answer for one declaration depends on a value: a function-typed value or an untyped one. The only answers a value can replace
/// (`03-design.md` §7). `NoDeclaration` on a call's result is one too since TC6 (`resolve_from_env`).
fn is_open_entry(resolved: &Resolved<'_>) -> bool {
    matches!(
        resolved,
        Resolved::Unknown(Why::FunctionTypedValue | Why::AnyOrUntyped)
    )
}

/// What the targets for the members of a value are (`members`), and what they leave to the caller.
struct Members<'p> {
    targets: Vec<Targeted<'p>>,
    /// A member could not be turned into a function: the value stays open at the site.
    open: bool,
    /// `Undefined` was a member (a parameter nobody passed): the caller says whether that is a note (`callee_undefined`), since only a site that has no callee
    /// because of it can say so.
    saw_undefined: bool,
    /// The checker says a function of the value does not fit the callee's type: one mark is due for the site (D61).
    mismatch: bool,
}

/// The targets for each member of `value` at the site `site_index` of `f`, **the one place** that makes them, so the two ways the layer speaks (replacing an
/// open entry, adding beside a named function) cannot drift apart: a function is a call (the tripwire is asked first: the checker agrees it fits the callee's
/// type, or could not be asked inside generic code, or it does not fit and the mark is due), an anonymous function is `anonymous_function_called`, `undefined`
/// is reported, not noted (`Members::saw_undefined`: only the open-entry path notes `callee_undefined`, the new path never). A function in `already` (what the engine calls at this site) is skipped before the tripwire is asked, and an
/// anonymous function is skipped when `anon_already` (the engine's answer already has its mark: drawing it again would add the same edge and count it as added).
/// A site gets **one** `anonymous_function_called` target however many anonymous members the value holds (`Anon`, `AnonArrow`, `AnonFunction` in any mix): which
/// anonymous function is called is not said, so a second target adds nothing, and the first one sets `anon_already` for the rest.
/// A closure is the function it names, a call that carries the list it captured (`07-tc3` §4), and the tripwire and the skip see it as that function.
/// A class (TC4 step 7) is a construction when the site is a `new` or a JSX tag (`constructs`; `jsx` is the tag), drawn as the engine draws `new C()`; at any other
/// site it is no target and the value is open.
#[expect(
    clippy::too_many_arguments,
    reason = "the one place that makes the targets of a value; `constructs` and `jsx` (TC4 step 7) are two facts of the site, not worth a struct for one caller pair"
)]
fn members<'p>(
    lang: &TypeScript<'p>,
    f: Func<'p>,
    site_index: usize,
    value: &Value,
    already: &[Func<'p>],
    mut anon_already: bool,
    constructs: bool,
    jsx: bool,
) -> Members<'p> {
    let mut found = Members {
        targets: Vec::new(),
        open: false,
        saw_undefined: false,
        mismatch: false,
    };
    // in the order of the stable ids the graph names the functions by, not of their numbers: a file's number is given the first time one of its defs is asked
    // for, so it depends on what a project was asked before, and a limit on the contexts cuts at whichever target is made later (the review before TC3, §1.2)
    let mut ordered: Vec<&One> = value.known().iter().collect();
    if ordered.len() > 1 {
        ordered.sort_by_cached_key(|one| member_order(lang, one));
    }
    for one in ordered {
        // no `_` arm: a kind of member a later phase adds is decided here before this compiles
        let (def, captures) = match one {
            One::Fn(def) => (Some(def), None),
            One::Closure(def, captures) => (Some(def), Some(*captures)),
            One::Anon(..)
            | One::AnonArrow
            | One::AnonFunction
            | One::Undefined
            | One::Object(_)
            | One::Class(_)
            | One::Instance(_) => (None, None),
        };
        match one {
            One::Fn(_) | One::Closure(..) => match lang.sem.func(*def.expect("a function")) {
                Some(func) if already.contains(&func) => {}
                Some(func) => {
                    // the tripwire: the checker agrees that the function fits the callee's type, or the layer says it could not ask (inside generic code).
                    // A failure is drawn, counted, and marked at the site with its own reason (D61); it does not open the value.
                    match lang.fits(f, site_index, func) {
                        Fits::Yes => {}
                        Fits::Unchecked => lang.note_walk(VALUE_TYPE_UNCHECKED),
                        Fits::No => {
                            lang.note_walk(VALUE_TYPE_MISMATCH);
                            found.mismatch = true;
                        }
                    }
                    found
                        .targets
                        .push((Target::Call(func, KeyId::OPEN), captures));
                }
                None => found.open = true,
            },
            // an anonymous function is `AnonArrow` or `AnonFunction` in the body of a callee, where its key holds it
            One::Anon(..) | One::AnonArrow | One::AnonFunction if anon_already => {}
            // one target per site: which anonymous function is called is not said, so a second would add nothing
            One::Anon(..) | One::AnonArrow | One::AnonFunction => {
                found.targets.push((
                    Target::Unresolved(Reason::new(Why::AnonymousFunctionCalled.counter())),
                    None,
                ));
                anon_already = true;
            }
            One::Undefined => found.saw_undefined = true,
            // an object is not a function: the call is something the layer cannot turn into a target (TC4 step 5 gives a member call its answer)
            One::Object(_) => found.open = true,
            // an instance is not a function: called as one, the value is open
            One::Instance(_) => found.open = true,
            // a class is constructed by `new` and by a JSX tag (TC4 step 7); a call of a class is no target, so the value is open there
            One::Class(class) => match lang.sem.func(*class) {
                Some(_) if !constructs => found.open = true,
                Some(class) if already.contains(&class) => {}
                Some(class) => {
                    let (class, init) = construction(lang, class, jsx);
                    found
                        .targets
                        .push((Target::Construct { class, init }, None));
                }
                None => found.open = true,
            },
        }
    }
    found
}

/// Where a member goes among the others of a value: functions and closures by the stable id of the function, then anonymous functions by the stable id of the
/// def they are written in and their number, then the rest. A tie (two closures of one function) keeps the value's own order (`sort_by_cached_key` is stable).
fn member_order(lang: &TypeScript<'_>, one: &One) -> (u8, Option<StableDef>, u32) {
    let id = |def: DefId| {
        lang.sem
            .func(def)
            .map(|func| lang.sem.describe(func, lang.style).id)
    };
    match one {
        One::Fn(def) | One::Closure(def, _) | One::Class(def) | One::Instance(def) => {
            (0, id(*def), 0)
        }
        One::Anon(def, number) => (1, id(*def), *number),
        One::AnonArrow => (2, None, 0),
        One::Undefined | One::AnonFunction => (3, None, 0),
        One::Object(id) => (4, None, id.index()),
    }
}

/// The field reads (`Expr::Field`) of `expr`: itself, or the members of its `OneOf` (the table writes the member read of the object beside it).
fn field_reads<'e>(expr: &'e Expr, found: &mut Vec<&'e FieldRead>) {
    match expr {
        Expr::Field(read) => found.push(read),
        Expr::OneOf(members) => members.iter().for_each(|member| field_reads(member, found)),
        _ => {}
    }
}

/// Whether `expr` is a name the layer tracks (a variable, or a parameter: a parameter is a variable too, D59), or has one among the members of its `OneOf`. A def
/// or an anonymous function written as the callee is not a name: the engine's answer for it is the whole answer.
fn holds_name(expr: &Expr) -> bool {
    match expr {
        Expr::Var(_) | Expr::Param(_) | Expr::This(_) => true,
        // a call's value is what the callee returns (TC6 step 4): a value the layer may know, as a name's is
        Expr::Call(_) => true,
        Expr::OneOf(members) => members.iter().any(holds_name),
        // a member read of a name is a name (TC4 step 5): `s.save` holds what `s` holds; an object, an omission and a default are not
        Expr::Member(inner, _) => holds_name(inner),
        // a field read holds what its object holds (TC5 step 4c)
        Expr::Field(read) => holds_name(&read.object),
        Expr::Unknown
        | Expr::Data
        | Expr::Undefined
        | Expr::Def(_)
        | Expr::Anon(_)
        | Expr::Class(_)
        | Expr::Object(_)
        | Expr::Omit(..)
        | Expr::Default(..)
        | Expr::New(_) => false,
    }
}

/// Whether `expr` reads a row of this body's variables that has two or more sources: its assignments, and what was passed when it is a parameter. A read is a
/// `Var` of this def, a parameter the body writes, or a member of either. Only a capable row counts.
fn reads_many_sources(env: &Env, expr: &Expr) -> bool {
    let row = match expr {
        Expr::Var(id) if id.def == env.def => env.flow.var_index(id.at),
        Expr::Param(index) => env
            .flow
            .params
            .get(*index as usize)
            .filter(|param| param.assigned)
            .and_then(|_| env.flow.param_var(*index)),
        Expr::OneOf(members) => {
            return members.iter().any(|member| reads_many_sources(env, member));
        }
        // a row is read through a member (TC4 step 5): `s.save` reads the row of `s`; an object, an omission and a default read none
        Expr::Member(inner, _) => return reads_many_sources(env, inner),
        // a field read reads the row its object reads (TC5 step 4c)
        Expr::Field(read) => return reads_many_sources(env, &read.object),
        Expr::Var(_)
        | Expr::Unknown
        | Expr::Data
        | Expr::Undefined
        | Expr::Def(_)
        | Expr::Anon(_)
        | Expr::Class(_)
        | Expr::Object(_)
        | Expr::Omit(..)
        | Expr::Default(..)
        | Expr::New(_)
        | Expr::Call(_)
        | Expr::This(_) => None,
    };
    row.map(|row| &env.flow.vars[row]).is_some_and(|var| {
        var.capable && var.assigned.len() + usize::from(var.param.is_some()) >= 2
    })
}

/// Whether the callee or an argument of the site reads a variable with more than one source (`reads_many_sources`).
fn site_reads_many_sources(env: &Env, site_index: usize) -> bool {
    let Some(site) = env.flow.sites.get(site_index) else {
        return false;
    };
    reads_many_sources(env, &site.callee)
        || site
            .args
            .iter()
            .flat_map(|args| args.iter())
            .any(|arg| reads_many_sources(env, &arg.value))
}

/// What the context layer says the site at `site_index` calls, given the engine's answer `found`; `None` when it does not speak, and then the engine's
/// answer stands as it was. Two ways to speak, both only where the callee's value has a known member (`06-tc2` §10, step 5a):
///
/// - **`found` has an open entry**: the targets are the engine's entries that are not open, then one for each member of the value (`members`), then one
///   `value_type_mismatch` mark if due (D61), then the open entries again if the value is open (a write we cannot read, a way in we do not track).
/// - **`found` has none, and the layer knows `LOCALS`, and the callee reads a variable or a parameter, itself or through members** (`07-tc3` §3, D59): the engine named a function through its
///   type and the value may hold more. The targets are **all** the engine's, then one for each member it does not already call, then the mark if due. The
///   layer adds and never removes; if nothing is added, the engine's answer stands. One exception, `field_replaced` (TC5 step 4c-3, D75): an engine entry that is a
///   class field's initializer the constructors replaced is left out.
fn resolve_from_env<'p>(
    lang: &Walking<'_, 'p>,
    env: &Env,
    f: Func<'p>,
    site_index: usize,
    found: &[Resolved<'p>],
    jsx: bool,
) -> Option<Spoken<'p>> {
    let _origin = crate::probe::scope("callee");
    let site = env.flow.sites.get(site_index)?;
    // a class is constructed by `new` and by a JSX tag, never by a call (TC4 step 7)
    let constructs = matches!(site.kind, FlowKind::New | FlowKind::Jsx);
    // a callee that is a call's result (`ident(handler)()`): the engine names no declaration for it, and that is "not known", as a function-typed value is, so the
    // layer's answer takes its place when it has one (TC6 step 4, `10-tc6` §1 rows 2 and 6)
    let call_result = is_call_result(&site.callee);
    let is_open = |resolved: &Resolved<'_>| {
        is_open_entry(resolved)
            || (call_result && matches!(resolved, Resolved::Unknown(Why::NoDeclaration)))
    };
    if !found.iter().any(is_open) {
        if let Some(spoken) = replaced(lang, env, f, site_index, found) {
            return Some(spoken);
        }
        if let Some(spoken) = field_replaced(lang, env, f, site_index, found, constructs, jsx) {
            return Some(spoken);
        }
        if !lang.knows(Caps::LOCALS) || !holds_name(&site.callee) {
            return None;
        }
        let value = eval(lang, env, &site.callee);
        if value.known().is_empty() {
            return None;
        }
        // the functions the engine already calls here (a class is a construction, not a call)
        let already: Vec<Func<'p>> = found
            .iter()
            .filter_map(|resolved| match resolved {
                Resolved::Def(def) if lang.sem.kind_of(*def, lang.style) != DefKind::Class => {
                    Some(*def)
                }
                _ => None,
            })
            .collect();
        let anon_already = found.contains(&Resolved::Unknown(Why::AnonymousFunctionCalled));
        let added = members(
            lang,
            f,
            site_index,
            &value,
            &already,
            anon_already,
            constructs,
            jsx,
        );
        if added.targets.is_empty() && !added.mismatch {
            return None;
        }
        lang.note_walk(VARIABLE_ADDED_TO_ENGINE);
        // the engine's answer first, all of it; `target` is asked only now, since it counts what it draws
        let mut targets: Vec<Targeted<'p>> = found
            .iter()
            .cloned()
            .map(|resolved| (target(lang, resolved, jsx), None))
            .collect();
        targets.extend(added.targets);
        if added.mismatch {
            targets.push((Target::Unresolved(Reason::new(VALUE_TYPE_MISMATCH)), None));
        }
        return Some(Spoken {
            targets,
            open_drawn: true,
            emptied: false,
        });
    }
    if lang.knows(Caps::INSTANCES)
        && let Some(receiver) = &site.receiver
        && eval(lang, env, &receiver.expr).known().iter().any(|one| {
            matches!(one, One::Instance(class) if World::member(lang, *class, &receiver.name) == MemberOf::External)
        })
    {
        lang.note_walk(INSTANCE_MEMBER_EXTERNAL);
    }
    let value = eval(lang, env, &site.callee);
    if value.known().is_empty() {
        return None;
    }
    let mut targets: Vec<Targeted<'p>> = found
        .iter()
        .filter(|resolved| !is_open(resolved))
        .cloned()
        .map(|resolved| (target(lang, resolved, jsx), None))
        .collect();
    // a member that cannot be turned into a function leaves the value open at this site
    let made = members(lang, f, site_index, &value, &[], false, constructs, jsx);
    let open = value.is_open() || made.open;
    if made.saw_undefined {
        lang.note_walk(CALLEE_UNDEFINED);
    }
    targets.extend(made.targets);
    if made.mismatch {
        // one mark for the site, however many of the value's functions failed
        targets.push((Target::Unresolved(Reason::new(VALUE_TYPE_MISMATCH)), None));
    }
    if open {
        targets.extend(
            found
                .iter()
                .filter(|resolved| is_open(resolved))
                .cloned()
                .map(|resolved| (target(lang, resolved, jsx), None)),
        );
    }
    let emptied = made.saw_undefined && targets.is_empty();
    Some(Spoken {
        targets,
        open_drawn: open,
        emptied,
    })
}

/// The one place the layer removes an engine edge on purpose (TC5 step 3, `09-tc5` §4): `emit(new JsonWriter())` with `emit(w: Writer)`, `Writer` a class. The
/// engine says `Writer.write`, the declared type's method; JavaScript runs the method of the object's own class. `None` unless **all** hold:
///
/// - the layer knows `INSTANCES`, and every entry of `found` is a def that is not a class;
/// - the site is `r.m()`, and `r` evaluates to a value that is complete, not empty, and holds only instances;
/// - for each instance's class `C`, `m` on `C` is a def with a body (`World::member`) that is one of the engine's defs **or overrides one**: its class and
///   the engine def's class are the `around` of their tables, and the engine's class is among the first's bases (`World::bases`: the class itself, then
///   each project base class).
///
/// Then the targets are those defs, in the order of `member_order`. If they are the engine's own defs, nothing is said (today's rule runs). Otherwise the
/// site is counted (`INSTANCE_DISPATCH_REPLACED`) and listed (`TypeScript::note_replaced`), so a test can allow exactly these lost edges. An open value, a
/// signature, a library member and a receiver that is not a project instance all leave the engine's answer as it was.
fn replaced<'p>(
    lang: &Walking<'_, 'p>,
    env: &Env,
    f: Func<'p>,
    site_index: usize,
    found: &[Resolved<'p>],
) -> Option<Spoken<'p>> {
    let _origin = crate::probe::scope("callee");
    if !lang.knows(Caps::INSTANCES) || found.is_empty() {
        return None;
    }
    let site = env.flow.sites.get(site_index)?;
    let receiver = site.receiver.as_ref()?;
    let mut engine: Vec<Func<'p>> = Vec::new();
    for resolved in found {
        match resolved {
            Resolved::Def(def) if lang.sem.kind_of(*def, lang.style) != DefKind::Class => {
                engine.push(*def);
            }
            _ => return None,
        }
    }
    let value = eval(lang, env, &receiver.expr);
    if value.is_open() || value.known().is_empty() {
        return None;
    }
    let engine_ids: Vec<DefId> = engine.iter().map(|def| lang.sem.def_id(*def)).collect();
    let class_of = |def: DefId| World::flow(lang, def).and_then(|flow| flow.around);
    let overrides = |def: DefId, base: DefId| match (class_of(def), class_of(base)) {
        (Some(class), Some(base_class)) => World::bases(lang, class).contains(&base_class),
        _ => false,
    };
    let mut replacing: Vec<DefId> = Vec::new();
    // a member that is a field (D75): what it gives is `last` of its class's field, none when empty
    let mut field = false;
    // a field's `last` may hold a function the layer did not follow: the site keeps one `function_typed_value` beside what it draws
    let mut unfollowed = false;
    for one in value.known() {
        let One::Instance(class) = one else {
            return None;
        };
        let (named, given): (DefId, Vec<DefId>) = match World::member(lang, *class, &receiver.name)
        {
            MemberOf::Def(def) => (def, vec![def]),
            MemberOf::Field(init) => {
                field = true;
                // the field could not be followed: the rule does not speak, as `field_replaced` reads it
                let held = World::field_functions(lang, *class, &receiver.name)?;
                unfollowed |= held.unfollowed;
                (init, held.last.to_vec())
            }
            _ => return None,
        };
        if !engine_ids
            .iter()
            .any(|engine| *engine == named || overrides(named, *engine))
        {
            return None;
        }
        for def in given {
            if !replacing.contains(&def) {
                replacing.push(def);
            }
        }
    }
    let mut engine_set = engine_ids;
    engine_set.sort();
    engine_set.dedup();
    let mut replacing_set = replacing.clone();
    replacing_set.sort();
    // with a field among the members the rule acts only when some engine def is in none of the answers (else nothing would be removed, and `field_replaced`
    // speaks); without one, when the answers are not the engine's own
    let acts = if field {
        engine_set.iter().any(|def| !replacing_set.contains(def))
    } else {
        engine_set != replacing_set
    };
    if !acts {
        return None;
    }
    let mut by: Vec<Func<'p>> = replacing
        .iter()
        .map(|def| lang.sem.func(*def))
        .collect::<Option<_>>()?;
    by.sort_by_cached_key(|func| member_order(lang, &One::Fn(lang.sem.def_id(*func))));
    let site = *sites(lang.sem, f, lang.style)?.get(site_index)?;
    lang.note_walk(if field {
        FIELD_REPLACED
    } else {
        INSTANCE_DISPATCH_REPLACED
    });
    lang.note_replaced(f, site, &engine, &by, field);
    let targets: Vec<Targeted<'p>> = by
        .into_iter()
        .map(|func| (Target::Call(func, KeyId::OPEN), None))
        .collect();
    Some(Spoken {
        targets: or_function_typed_value(lang, targets, unfollowed),
        open_drawn: false,
        emptied: false,
    })
}

/// `targets`, then one `Unresolved` of `function_typed_value` when there are none (the layer took the engine's answer away and could not name another: rule 8)
/// or when `unfollowed` (a field whose engine entry was removed may hold a function the layer did not follow, `FieldFunctions::unfollowed`). Never two: none
/// is pushed when `targets` already has one. Counted under `FunctionOrigin::Other`, so the split by origin still adds up.
fn or_function_typed_value<'p>(
    lang: &TypeScript<'p>,
    mut targets: Vec<Targeted<'p>>,
    unfollowed: bool,
) -> Vec<Targeted<'p>> {
    let counter = Why::FunctionTypedValue.counter();
    let has_one = targets.iter().any(
        |(target, _)| matches!(target, Target::Unresolved(reason) if reason.as_str() == counter),
    );
    if has_one || (!targets.is_empty() && !unfollowed) {
        return targets;
    }
    lang.note_walk(FunctionOrigin::Other.counter());
    targets.push((Target::Unresolved(Reason::new(counter)), None));
    targets
}

/// The second way the layer removes an engine edge (TC5 step 4c-3, `09-tc5` §9): a call `r.m()` whose callee reads a class field and the engine names the field's
/// initializer, after `replaced` declined. Every object of the class that declares the field ran its
/// constructor, and one of a subclass did too or declared the field again; an object literal ran none and holds no initializer. So when the initializer is not
/// in `last` of the field (`World::field_functions`), the engine's entry for it is left out. The targets are the rest of `found`, then one for each member of the
/// callee's value that the engine does not call (`members`), then the mismatch mark if due; when nothing is left, `or_function_typed_value`. It goes on even when
/// the callee holds no name or the value holds nothing known. `None` unless all hold:
///
/// - the layer knows `INSTANCES`, the site is a call, and the callee is a field read or a `OneOf` with one;
/// - an entry of `found` is the initializer of such a read, and is not in `last` of its field.
///
/// Counted `FIELD_REPLACED`; the add-beside counter only when something was added. The record (`TypeScript::note_replaced`) has the left-out initializers as
/// `engine` and the functions of the targets added as `by`.
fn field_replaced<'p>(
    lang: &Walking<'_, 'p>,
    env: &Env,
    f: Func<'p>,
    site_index: usize,
    found: &[Resolved<'p>],
    constructs: bool,
    jsx: bool,
) -> Option<Spoken<'p>> {
    let _origin = crate::probe::scope("callee");
    let site = env.flow.sites.get(site_index)?;
    if !lang.knows(Caps::INSTANCES) || site.kind != FlowKind::Call {
        return None;
    }
    let mut reads = Vec::new();
    field_reads(&site.callee, &mut reads);
    if reads.is_empty() {
        return None;
    }
    let mut gone: Vec<Func<'p>> = Vec::new();
    // a field whose initializer is left out may hold a function the layer did not follow
    let mut unfollowed = false;
    for read in reads {
        let Some(init) = lang.sem.func(read.init) else {
            continue;
        };
        let named = found
            .iter()
            .any(|resolved| matches!(resolved, Resolved::Def(def) if *def == init));
        let held = World::field_functions(lang, read.class, &read.name);
        let kept = held
            .as_ref()
            .is_none_or(|held| held.last.contains(&read.init));
        if named && !kept {
            unfollowed |= held.is_some_and(|held| held.unfollowed);
            if !gone.contains(&init) {
                gone.push(init);
            }
        }
    }
    if gone.is_empty() {
        return None;
    }
    let value = eval(lang, env, &site.callee);
    let rest: Vec<&Resolved<'p>> = found
        .iter()
        .filter(|resolved| !matches!(resolved, Resolved::Def(def) if gone.contains(def)))
        .collect();
    let already: Vec<Func<'p>> = rest
        .iter()
        .filter_map(|resolved| match resolved {
            Resolved::Def(def) if lang.sem.kind_of(*def, lang.style) != DefKind::Class => {
                Some(*def)
            }
            _ => None,
        })
        .collect();
    let anon_already = found.contains(&Resolved::Unknown(Why::AnonymousFunctionCalled));
    let added = members(
        lang,
        f,
        site_index,
        &value,
        &already,
        anon_already,
        constructs,
        jsx,
    );
    lang.note_walk(FIELD_REPLACED);
    if !added.targets.is_empty() || added.mismatch {
        lang.note_walk(VARIABLE_ADDED_TO_ENGINE);
    }
    let by: Vec<Func<'p>> = added
        .targets
        .iter()
        .filter_map(|(target, _)| match target {
            Target::Call(func, _) => Some(*func),
            _ => None,
        })
        .collect();
    let at = *sites(lang.sem, f, lang.style)?.get(site_index)?;
    lang.note_replaced(f, at, &gone, &by, true);
    let mut targets: Vec<Targeted<'p>> = rest
        .into_iter()
        .cloned()
        .map(|resolved| (target(lang, resolved, jsx), None))
        .collect();
    targets.extend(added.targets);
    if added.mismatch {
        targets.push((Target::Unresolved(Reason::new(VALUE_TYPE_MISMATCH)), None));
    }
    Some(Spoken {
        targets: or_function_typed_value(lang, targets, unfollowed),
        open_drawn: false,
        emptied: false,
    })
}

/// What the engine said one declaration of a site is, in the solver's terms.
fn target<'p>(lang: &TypeScript<'p>, resolved: Resolved<'p>, jsx: bool) -> Target<TypeScript<'p>> {
    match resolved {
        // A class reached by `new` (or by `super(x)`, which names the base class) has nothing to walk as a body: it is a construction, and its `init` is
        // the constructor that runs, its own or the one it inherits. A function reached by `new` is a function: its body is the constructor, so it is a
        // call.
        Resolved::Def(def) if lang.sem.kind_of(def, lang.style) == DefKind::Class => {
            let (class, init) = construction(lang, def, jsx);
            Target::Construct { class, init }
        }
        Resolved::Def(def) => Target::Call(def, KeyId::OPEN),
        Resolved::External { package, name, .. } => Target::External(External { package, name }),
        // D56: **the one place** that decides how a function a library made is drawn. Today an `External` named after the call that made it and the path to
        // the name (`useState()[1]`); a different display later is a change of these lines alone.
        Resolved::LibraryMade {
            package,
            maker,
            path,
        } => {
            lang.note_body(LIBRARY_MADE);
            Target::External(External {
                package,
                name: format!("{maker}{path}"),
            })
        }
        Resolved::Unknown(why) => Target::Unresolved(Reason::new(why.counter())),
    }
}

/// What constructing `class` is: the class, and the constructor that runs, its own or the one it inherits (`None` when there is none to enter). Counts what
/// the construction runs and does not draw, and the limits that left `init` empty. A `new C()` site and a class taken as an entry are the same construction,
/// so both come here and have the same tree and the same counters.
pub(crate) fn construction<'p>(
    lang: &TypeScript<'p>,
    class: Func<'p>,
    jsx: bool,
) -> (Func<'p>, Option<(Func<'p>, Key)>) {
    let (init, chain) = lang.sem.init_chain(class, lang.style);
    // what the construction runs and does not draw: the instance field initializers of each class it goes through, and a class component's `render`
    let undrawn: usize = chain
        .iter()
        .map(|class| lang.sem.initializer_sites(*class, lang.style).len())
        .sum();
    lang.note_uncovered(&vec![Uncovered::ConstructInitializerSite; undrawn]);
    if jsx && lang.sem.has_render(class, lang.style) {
        lang.note_uncovered(&[Uncovered::ClassComponentRender]);
    }
    let init = match init {
        Init::Enter(init) => Some((init, KeyId::OPEN)),
        Init::Nothing => None,
        // no constructor to enter, and it is a limit rather than an answer: say so on the graph (rule 8)
        Init::External => {
            lang.note_body(INHERITED_EXTERNAL);
            None
        }
        Init::Unknown => {
            lang.note_body(INHERITED_UNKNOWN);
            None
        }
    };
    (class, init)
}

/// The sites of `func`'s body in source order, each a byte range **relative to the start of the def** (`Def::range.start`), so an edit above the
/// def does not move them. `None` for a def with no node in the program's tree (`FileDefs::nodes`: a bug in one of the two parses): the caller says so
/// on the graph and counts it (`def_without_node`) instead of reporting a body with no calls.
fn sites(sem: &Sem, func: Func<'_>, style: MarkerStyle<'_>) -> Option<Vec<Site>> {
    let spans = sem.call_sites(func, style)?;
    let start = sem.range_of(func, style).start;
    Some(
        spans
            .into_iter()
            .map(|span| {
                Site::new(
                    span.start.saturating_sub(start),
                    span.end.saturating_sub(start),
                )
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use typescript_syntax::Placement;

    use super::*;

    const STYLE: MarkerStyle<'static> = MarkerStyle {
        label: "ID",
        placement: Placement::Docstring,
    };

    #[test]
    fn sites_are_relative_to_the_start_of_the_def_and_in_source_order() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sites");
        let sem = Sem::open(&root, Path::new("src/sites.ts")).unwrap();
        let text = std::fs::read_to_string(root.join("src/sites.ts")).unwrap();
        let plain = sem.entry("src/sites.ts", "plain", 0, STYLE).unwrap();
        let start = sem.range_of(plain, STYLE).start;
        let found = sites(&sem, plain, STYLE).unwrap();
        // adding the def's start gives the callee back in the file
        let callees: Vec<&str> = found
            .iter()
            .map(|site| &text[(start + site.start) as usize..(start + site.end) as usize])
            .collect();
        assert_eq!(
            callees,
            ["f", "a.b", "a?.b", "obj.x.y", "a[\"key\"]", "(g)"]
        );
        assert!(found.windows(2).all(|pair| pair[0] < pair[1]), "{found:?}");
        // the first site is inside the body, not at the def's first byte
        assert!(found[0].start > 0);
    }

    #[test]
    fn moving_a_def_does_not_change_its_sites() {
        // the same function under a different amount of text above it: the relative sites are the same
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sites");
        let sem = Sem::open(&root, Path::new("src/sites.ts")).unwrap();
        let at = |qualname: &str| {
            let func = sem.entry("src/sites.ts", qualname, 0, STYLE).unwrap();
            sites(&sem, func, STYLE).unwrap()
        };
        // `Widget.method` and `table.load` both hold exactly `f();` as their body, at different places in the file and under different headers
        let method = at("Widget.method");
        let load = at("table.load");
        assert_eq!(method.len(), 1);
        assert_eq!(load.len(), 1);
        assert_eq!(method[0].end - method[0].start, load[0].end - load[0].start);
    }

    #[test]
    fn the_hand_overs_of_a_body_are_sites_among_its_calls_in_source_order() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/handed-over");
        let sem = Sem::open(&root, Path::new("src/main.ts")).unwrap();
        let both = sem
            .entry("src/main.ts", "constArrowCalled", 0, STYLE)
            .unwrap();
        let lang = TypeScript::new(&sem, STYLE);
        let walking = Walking::new(&lang, &crate::calls::tests::Nothing, both);
        let summary = body(&walking, both, None, &Cancel::new());
        // `register(both); both();`: the call of `register`, the hand-over of `both` (the argument), then the call of `both`
        let shape: Vec<bool> = summary.sites.iter().map(|s| s.passed).collect();
        assert_eq!(shape, [false, true, false]);
        let starts: Vec<u32> = summary.sites.iter().map(|s| s.site.start).collect();
        assert!(starts.windows(2).all(|w| w[0] < w[1]), "{starts:?}");
        // the hand-over names one def, as a call target, so the solver walks it
        assert_eq!(summary.sites[1].targets.len(), 1);
        assert!(matches!(summary.sites[1].targets[0], Target::Call(..)));
    }
}
