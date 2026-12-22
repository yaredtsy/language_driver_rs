//! What an expression of a table can be (`docs/03-typescript/12-context-layer/03-design.md` §3, §7). What it needs that is not in the table it asks
//! through `World`, so a test answers by hand and the file has no tie to the engine (§15.4).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::caps::Caps;
use crate::env::{Env, MODULE_READS_MODULE, VARIABLE_ROUNDS_CAPPED};
use crate::flow::{DefId, Expr, FieldFunctions, FieldRead, Flow, MemberOf, Part, Slot, VarId};
use crate::key::KeyId;
use crate::needs::{Reads, each_in};
use crate::nested::{CaptureList, ObjectData, VALUE_WIDENED_DEPTH, VALUE_WIDENED_MEMBERS};
use crate::trust::{self, Calls, Trust};
use crate::value::{Captures, ObjectId, One, Value};

/// How many rounds `solve` repeats before it gives up and opens every variable of the body (`07-tc3` §3). A chain of rows each reading the next settles in as
/// many rounds as it is long, so this is also the longest chain that is read exactly.
const MAX_ROUNDS: usize = 32;

// 🦀 Inside this file the world is a `&dyn World` (a reference that carries a table of the trait's methods), not a generic `&impl World`: `solve` wraps the world
// in a `Quiet` and evaluates through it, and a generic would then be instantiated for `Quiet<Quiet<Quiet<…>>>` without end, which the compiler refuses.

/// What the evaluator asks that is not in a `Flow`. `TypeScript` answers it (`calls.rs`); a test answers it by hand. `member` comes with TC5.
pub(crate) trait World {
    /// The table of `def`'s body; `None` when it has none.
    fn flow(&self, def: DefId) -> Option<Arc<Flow>>;
    /// The nearest def of the outline that holds `def` (`Flow::around`): `None` for a def at the top of its file. A fact of the outline, so a world that has
    /// no table to read it from need not make one; the default body reads it from the table, for the worlds that are made of tables.
    fn around(&self, def: DefId) -> Option<DefId> {
        self.flow(def).and_then(|flow| flow.around)
    }
    /// A join passed the cap of a value set: the world counts it (`value_widened_set`). No default body, so a world cannot forget to count.
    fn widened(&self);
    /// Whether the layer runs with all of `caps` (a phase whose bit is off is the phase before it).
    fn knows(&self, caps: Caps) -> bool;
    /// Count one more of `key`, a fact of what this context did.
    fn note(&self, key: &'static str);
    /// The variables of the functions around `def` that `def` needs to be given (`needs::needs_of_component`), sorted by `VarId`: kept by the world for the
    /// request, so each def is asked once.
    fn needs(&self, def: DefId) -> Arc<[VarId]>;
    /// What `def` needs when the world has already worked it out, without working anything out: `needs::needs_of_component` does not solve such a def again
    /// (its set covers everything it reaches).
    fn needs_known(&self, def: DefId) -> Option<Arc<[VarId]>>;
    /// For each parameter of `def` (in `Flow::params` order): whether its value can reach a call of the body, and **last**, one more flag, for the def's own
    /// `this` (TC5 step 4): `params.len() + 1` flags, also for a def with no parameter; empty for a def with no table (`relevance::relevant`). Kept by the
    /// world, as `needs` is, since it is a fact of the code.
    fn relevant(&self, def: DefId) -> Arc<[bool]>;
    /// What the program says of the object `var` holds (`trust::trust_of_component`, `08-tc4` §5): whether it can be trusted (no use of it, in its whole scope
    /// and in every function it is handed to, can change its members), and the methods called on it (step 4d). Kept by the world, as `relevant` is, since it is
    /// a fact of the code.
    fn trust(&self, var: VarId) -> Trust;
    /// `trust` when the world has already worked it out, without working anything out: `trust_of_component` does not follow such a variable (its
    /// answer covers everything it reaches).
    fn trust_known(&self, var: VarId) -> Option<Trust>;
    /// `list` interned (`Nested::intern`): the number of its normal form, `None` when nothing is left, and how many inner closures were cut. It counts
    /// nothing: the caller notes the cuts, so a quiet world stays quiet.
    fn capture(&self, list: Vec<(VarId, Value)>) -> (Option<Captures>, u32);
    /// A copy of the list `captures` stands for.
    fn captured(&self, captures: Captures) -> CaptureList;
    /// An object with these members interned (`Nested::intern_object`): the number of its normal form, `None` when it has more than `MAX_MEMBERS` (the caller
    /// makes the value unknown and counts `value_widened_members`), and how many closures and objects inside it were cut. It counts nothing, as `capture` does.
    fn object(&self, members: Vec<(Box<str>, Value)>, complete: bool) -> (Option<ObjectId>, u32);
    /// A copy of the object `id` stands for.
    fn object_data(&self, id: ObjectId) -> ObjectData;
    /// The value of `var`, a variable of a file's own code (`DefId::index` is `None`): its row of that file's table, solved under the open key, kept for the
    /// request. Unknown when the file has no table.
    fn module_value(&self, var: VarId) -> Value;
    /// Whether the code of one file reads a variable of another file through `module_value` (TC6 step 6, behind `Caps::FILES`, off by default, D93: a walk asks
    /// that file's context through the solver, and an import cycle is a group). Otherwise, and in a world with no walk to ask through, no: a variable of another
    /// file is unknown there, counted `module_reads_module`.
    fn files_read_files(&self) -> bool {
        false
    }
    /// What `name` is on an instance of the project class `class` (TC5, `09-tc5` §9 row 4).
    fn member(&self, class: DefId, name: &str) -> MemberOf;
    /// `class`, then each project base class in order (TC5, `09-tc5` §9 row 4).
    fn bases(&self, class: DefId) -> Arc<[DefId]>;
    /// The functions the field `name` of `class` holds (TC5 step 4c, D75); `None` when it is not a non-static class property with a function as its initializer.
    fn field_functions(&self, class: DefId, name: &str) -> Option<Arc<FieldFunctions>>;
    /// The project class the static type of the receiver or an argument of the site `site_index` of `def` is an instance of (TC5 step 6b): asked where it is used.
    /// `value` is what the table wrote for that node.
    fn static_class_at(
        &self,
        def: DefId,
        site_index: usize,
        slot: Slot,
        value: &Expr,
    ) -> Option<DefId>;
    /// What the context `(def, key)` returns (TC6 step 4, `09-return-values` §5): final, or, inside a cycle, the value so far (data, "nothing yet", at first).
    /// Unknown when the solver cut the walk, and in a world that has no solver to ask (a table made by hand, `needs`, `relevant`, `trust`: facts of the code).
    fn returns(&self, def: DefId, key: KeyId) -> Value;
    /// What the site `site` of the body `env` is the walk of can reach, **as the layer resolves it** (so a callee found through a parameter counts), resolved
    /// once for each walk and kept. `None`: the site is being resolved now (it was asked for from inside its own resolution), which `eval` reads as "nothing
    /// yet". A world with no walk answers `[Unknown]`.
    fn call_targets(&self, env: &Env, site: usize) -> Option<Arc<[CallTarget]>>;
}

/// What a call site can reach, in the terms `eval` needs (`World::call_targets`): the context a call enters, the class a construction makes, or nothing that
/// `eval` can read (an `External`, an `Unresolved`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallTarget {
    /// A call of `def` under `key`: its value is what the context returns.
    Call(DefId, KeyId),
    /// A construction of `class`: an instance of it, as `Expr::New` gives.
    Construct(DefId),
    /// An external function, an unresolved callee: not read.
    Unknown,
}

/// A world that counts nothing: `solve` asks the same questions many times over while it settles, and the facts are said once, in its last round.
/// Everything else it passes through to the world it wraps.
struct Quiet<'w>(&'w dyn World);

impl World for Quiet<'_> {
    fn flow(&self, def: DefId) -> Option<Arc<Flow>> {
        self.0.flow(def)
    }

    fn around(&self, def: DefId) -> Option<DefId> {
        self.0.around(def)
    }

    fn widened(&self) {}

    fn knows(&self, caps: Caps) -> bool {
        self.0.knows(caps)
    }

    fn note(&self, _key: &'static str) {}

    fn needs(&self, def: DefId) -> Arc<[VarId]> {
        self.0.needs(def)
    }

    fn needs_known(&self, def: DefId) -> Option<Arc<[VarId]>> {
        self.0.needs_known(def)
    }

    fn relevant(&self, def: DefId) -> Arc<[bool]> {
        self.0.relevant(def)
    }

    fn trust(&self, var: VarId) -> Trust {
        self.0.trust(var)
    }

    fn trust_known(&self, var: VarId) -> Option<Trust> {
        self.0.trust_known(var)
    }

    fn capture(&self, list: Vec<(VarId, Value)>) -> (Option<Captures>, u32) {
        self.0.capture(list)
    }

    fn captured(&self, captures: Captures) -> CaptureList {
        self.0.captured(captures)
    }

    // an object must be interned the same in every round, so the quiet world asks the one it wraps
    fn object(&self, members: Vec<(Box<str>, Value)>, complete: bool) -> (Option<ObjectId>, u32) {
        self.0.object(members, complete)
    }

    fn object_data(&self, id: ObjectId) -> ObjectData {
        self.0.object_data(id)
    }

    fn module_value(&self, var: VarId) -> Value {
        self.0.module_value(var)
    }

    fn files_read_files(&self) -> bool {
        self.0.files_read_files()
    }

    fn member(&self, class: DefId, name: &str) -> MemberOf {
        self.0.member(class, name)
    }

    fn bases(&self, class: DefId) -> Arc<[DefId]> {
        self.0.bases(class)
    }

    fn field_functions(&self, class: DefId, name: &str) -> Option<Arc<FieldFunctions>> {
        self.0.field_functions(class, name)
    }

    fn static_class_at(
        &self,
        def: DefId,
        site_index: usize,
        slot: Slot,
        value: &Expr,
    ) -> Option<DefId> {
        self.0.static_class_at(def, site_index, slot, value)
    }

    fn returns(&self, def: DefId, key: KeyId) -> Value {
        self.0.returns(def, key)
    }

    fn call_targets(&self, env: &Env, site: usize) -> Option<Arc<[CallTarget]>> {
        self.0.call_targets(env, site)
    }
}

/// Where the value of a variable comes from while an expression is evaluated.
#[derive(Clone, Copy)]
enum Vars<'a> {
    /// The settled values of `Env::vars`, solved the first time they are read.
    Solved,
    /// The values of the round `solve` is in the middle of.
    Current(&'a [Value]),
}

/// `a` joined with `b`: the one place `eval` joins. A join whose result is wide when neither side was is where a set is cut, so it is counted here.
pub(crate) fn join(world: &dyn World, a: &Value, b: &Value) -> Value {
    let joined = a.join(b);
    if joined.is_wide() && !a.is_wide() && !b.is_wide() {
        world.widened();
    }
    joined
}

/// What `expr` can be, in `env` (`06-tc2` §3, step 3). One arm per variant and no `_`, so a variant a later phase adds does not compile until this
/// decides it.
pub(crate) fn eval(world: &impl World, env: &Env, expr: &Expr) -> Value {
    eval_below(world, env, expr, u32::MAX, Vars::Solved)
}

/// `eval`, where a parameter at place `below` or after it is unknown: a default sees only the parameters before its own (a later one is not bound yet,
/// and its own name would loop: `function f(a = a)`).
fn eval_below(world: &dyn World, env: &Env, expr: &Expr, below: u32, vars: Vars) -> Value {
    match expr {
        Expr::Unknown => Value::unknown(),
        Expr::Call(_) if !world.knows(Caps::RETURNS) => Value::unknown(),
        Expr::Call(site) => call_value(world, env, *site as usize, below, vars),
        Expr::Data => Value::data(),
        Expr::Undefined => Value::of([One::Undefined], false),
        Expr::Def(def) => function(world, env, *def, vars),
        Expr::Param(index) if *index < below => param(world, env, *index, vars),
        Expr::Param(_) => Value::unknown(),
        Expr::Anon(index) => Value::of([One::Anon(env.def, *index)], false),
        Expr::Var(id) => variable(world, env, *id, vars),
        Expr::New(_) if !world.knows(Caps::INSTANCES) => Value::unknown(),
        Expr::New(callee) => {
            let value = eval_below(world, env, callee, below, vars);
            if value.is_nothing() {
                Value::nothing()
            } else if value.is_wide() {
                Value::unknown()
            } else {
                let instances = value.known().iter().filter_map(|one| match one {
                    One::Class(class) => Some(One::Instance(*class)),
                    _ => None,
                });
                // open when the callee's value is, or holds anything that is not a class
                let open = value.is_open()
                    || value
                        .known()
                        .iter()
                        .any(|one| !matches!(one, One::Class(_)));
                Value::of(instances, open)
            }
        }
        // TC5 step 4a: the body's own `this` is what the key holds for it, opened when the body writes through it or lets it go (the objects of the value,
        // as `trust` does for a variable); an instance has nothing to open. Another def's `this` is 4b's.
        Expr::This(d) if world.knows(Caps::INSTANCES) && *d == env.def => {
            let this = env.key.this.clone();
            match &env.flow.this_uses {
                Some(uses) if uses.escapes => objects_opened(world, this),
                _ => this,
            }
        }
        // TC5 step 4b: the `this` of a def around, which a nested def captured. A nested def cannot know whether its outer def writes through `this`, so the
        // objects are opened. Not a row, so never through `as_read`.
        Expr::This(d) if world.knows(Caps::INSTANCES) && world.knows(Caps::CAPTURES) => {
            let this = VarId::this_of(*d);
            let captured = env
                .key
                .captured
                .binary_search_by_key(&this, |(var, _)| *var)
                .map_or_else(|_| Value::unknown(), |at| env.key.captured[at].1.clone());
            objects_opened(world, captured)
        }
        Expr::This(_) => Value::unknown(),
        // TC4 (`08-tc4` §3, §4): behind `OBJECTS`, which is not built yet; with it off these are unknown, as before step 2
        Expr::Member(..) | Expr::Object(_) | Expr::Omit(..) | Expr::Default(..)
            if !world.knows(Caps::OBJECTS) =>
        {
            Value::unknown()
        }
        // TC4 step 7: a class name is a constant, as a function is; behind `OBJECTS` so that with it off nothing moves
        Expr::Class(_) if !world.knows(Caps::OBJECTS) => Value::unknown(),
        Expr::Class(def) => Value::of([One::Class(*def)], false),
        Expr::Object(parts) => object_literal(world, env, parts, below, vars),
        Expr::Member(object, name) => {
            let value = eval_below(world, env, object, below, vars);
            member(world, &value, name)
        }
        // TC5 step 4c: the initializer of a class field, `Def(init)` until the layer knows instances
        Expr::Field(read) if !world.knows(Caps::INSTANCES) => function(world, env, read.init, vars),
        Expr::Field(read) => field_read(world, env, read, below, vars),
        Expr::Omit(object, names) => {
            let value = eval_below(world, env, object, below, vars);
            if value.is_nothing() {
                return Value::nothing();
            }
            match (value.known(), value.is_open()) {
                ([One::Object(id)], false) => {
                    let data = world.object_data(*id);
                    let members = data
                        .members
                        .iter()
                        .filter(|(name, _)| !names.contains(name))
                        .cloned()
                        .collect();
                    made_object(world, members, data.complete)
                }
                _ => Value::unknown(),
            }
        }
        Expr::Default(value, default) => {
            let value = eval_below(world, env, value, below, vars);
            defaulted(world, value, || {
                eval_below(world, env, default, below, vars)
            })
        }
        Expr::OneOf(members) => members
            .iter()
            .map(|member| eval_below(world, env, member, below, vars))
            .reduce(|a, b| join(world, &a, &b))
            .unwrap_or_else(Value::unknown),
    }
}

/// What a call used as a value is: the join, over the targets of the site as the layer resolves them (`World::call_targets`), of what each gives (TC6 step 4,
/// `10-tc6` §4). A call of a context is what the context returns (`World::returns`: final, or the value so far inside a cycle); a construction is an instance,
/// as `Expr::New` makes one; an `External` or an `Unresolved` target is unknown.
///
/// Rule 6 of `09-return-values` §5, which is this language's to keep: **reading "nothing yet" answers "nothing yet"**. A target the layer cannot read, at a
/// site whose callee is itself exactly data (`a()()` while `a()` is "nothing yet"), gives data and not unknown, and so does a site whose targets are being
/// resolved now. An unknown would stay (a value only grows), and whether it came would depend on the order the walks ran in.
fn call_value(world: &dyn World, env: &Env, site: usize, below: u32, vars: Vars) -> Value {
    // a site whose targets are being resolved now reads as "nothing yet"
    let Some(targets) = world.call_targets(env, site) else {
        return Value::nothing();
    };
    // what a target nothing can be read from gives: "nothing yet" when the callee is, data when it is data, unknown otherwise. Evaluated once, at the first such
    // target.
    let unread = || {
        let callee = env
            .flow
            .sites
            .get(site)
            .map(|flow| eval_below(world, env, &flow.callee, below, vars));
        match callee {
            Some(callee) if callee.is_nothing() => Value::nothing(),
            Some(callee) if !callee.is_wide() && !callee.is_open() && callee.known().is_empty() => {
                Value::data()
            }
            _ => Value::unknown(),
        }
    };
    let mut joined: Option<Value> = None;
    for target in targets.iter() {
        let value = match target {
            CallTarget::Call(def, key) => world.returns(*def, *key),
            CallTarget::Construct(class) if world.knows(Caps::INSTANCES) => {
                Value::of([One::Instance(*class)], false)
            }
            CallTarget::Construct(_) | CallTarget::Unknown => unread(),
        };
        joined = Some(match joined {
            None => value,
            Some(so_far) => join(world, &so_far, &value),
        });
    }
    // no target at all: the callee holds only `undefined`, or the site was not read
    joined.unwrap_or_else(unread)
}

/// `value` with `default`'s value joined in, always (D72): a default is a choice the layer does not decide, as both sides of an `if` are walked, so what was
/// passed and the default are both kept. `Undefined` is taken out of `value` because it is what the default replaces. One rule for a parameter's default
/// (`passed`) and a pattern element's `= d` (`Expr::Default`).
fn defaulted(world: &dyn World, value: Value, default: impl FnOnce() -> Value) -> Value {
    // a default of "nothing yet" is nothing yet: what was passed is not known, so neither is whether the default is taken
    if value.is_nothing() {
        return value;
    }
    join(world, &value.without(One::Undefined), &default())
}

/// The object with these members, as a value: interned by the world; no object (more than `MAX_MEMBERS` members) is unknown, counted
/// `value_widened_members`; each closure or object cut by the depth is counted `value_widened_depth`.
fn made_object(world: &dyn World, members: Vec<(Box<str>, Value)>, complete: bool) -> Value {
    let (made, cut) = world.object(members, complete);
    for _ in 0..cut {
        world.note(VALUE_WIDENED_DEPTH);
    }
    match made {
        Some(id) => Value::of([One::Object(id)], false),
        None => {
            world.note(VALUE_WIDENED_MEMBERS);
            Value::unknown()
        }
    }
}

/// An object literal (`08-tc4` §3): its parts in order. A later member of a name replaces an earlier one; a part the table cannot name, and a spread of
/// anything but one object or `undefined`, makes the object not complete and every member set before it open (the part may replace any of them).
fn object_literal(world: &dyn World, env: &Env, parts: &[Part], below: u32, vars: Vars) -> Value {
    let mut members: BTreeMap<Box<str>, Value> = BTreeMap::new();
    let mut complete = true;
    let open_every = |members: &mut BTreeMap<Box<str>, Value>| {
        for value in members.values_mut() {
            *value = value.join(&Value::unknown());
        }
    };
    for part in parts {
        match part {
            Part::Named(name, expr) => {
                members.insert(name.clone(), eval_below(world, env, expr, below, vars));
            }
            Part::Unnamed => {
                complete = false;
                open_every(&mut members);
            }
            Part::Spread(expr) => {
                let value = eval_below(world, env, expr, below, vars);
                match (value.known(), value.is_open()) {
                    // spreading nothing adds nothing
                    ([One::Undefined], false) => {}
                    ([One::Object(id)], false) => {
                        let data = world.object_data(*id);
                        if !data.complete {
                            complete = false;
                            open_every(&mut members);
                        }
                        for (name, value) in data.members.iter() {
                            members.insert(name.clone(), value.clone());
                        }
                    }
                    _ => {
                        complete = false;
                        open_every(&mut members);
                    }
                }
            }
        }
    }
    made_object(world, members.into_iter().collect(), complete)
}

/// The key of the counter in `Stats.language` for a read the method rule opens (step 4d, D68): a variable that is trusted, with a method called on it that may
/// write the object it is a member of. Counted at each read that this rule opens, so a read evaluated again, in the rounds of a cycle, counts again.
pub(crate) const OBJECT_OPENED_BY_METHOD: &str = "object_opened_by_method";

/// What a read of `var` gives, its value being `value` (`08-tc4` §10 row 11): when the world knows `OBJECTS` and `value` holds an object, `value` with its objects
/// opened (`objects_opened`) if `var` is not trusted (`World::trust`; `None`, a parameter with no row, is not trusted), or if it is trusted but a method called
/// on it may write the object (`changed_by_methods`, step 4d; counted as `OBJECT_OPENED_BY_METHOD`); else `value`. Trust is asked only of a value that holds an
/// object.
fn as_read(world: &dyn World, var: Option<VarId>, value: Value) -> Value {
    if !world.knows(Caps::OBJECTS)
        || !value
            .known()
            .iter()
            .any(|one| matches!(one, One::Object(_)))
    {
        return value;
    }
    let Some(var) = var else {
        return objects_opened(world, value);
    };
    let trust = world.trust(var);
    if !trust.trusted {
        return objects_opened(world, value);
    }
    if !trust.calls.is_empty() && changed_by_methods(world, &value, &trust.calls) {
        world.note(OBJECT_OPENED_BY_METHOD);
        return objects_opened(world, value);
    }
    value
}

/// Whether a method called on `value` (the names in `calls`) may write the object it is a member of (`08-tc4` §10, step 4d, D68).
///
/// The rule: a trusted variable's object is not opened for what the code does with it, but a method that is **called** on it can write through `this`. So the
/// objects of `value` (every `One::Object`, and the objects inside each member's value, at any depth) are searched for the names called, and the answer is yes
/// when a called name is a member that is open, or is missing from an object that is not complete, or holds a function that may write `this`: a def with no
/// table, a def that is not an arrow and has no `this_uses` (a class member, a constructor), a def whose `this_uses` is not trusted, a non-arrow `Anon`, or an
/// `AnonFunction` (an anonymous function has no table, so it cannot be seen). A def whose `this_uses` is trusted adds the methods it calls on `this` to the
/// names (`this.clear()` makes `clear` called), until the names stop growing. With `any` (a call by a name the table cannot read) every member counts as called,
/// and an object that is not complete is yes at once. An arrow, `AnonArrow`, `Undefined` and an object cannot write `this`. A method that is not called is not
/// looked at: it cannot write. A name is matched at any depth because a name does not say which object of the value it was called on: sound, and simpler than
/// paths through patterns and member reads. A member that is itself unknown is not opened here, since what it holds already reads unknown.
fn changed_by_methods(world: &dyn World, value: &Value, calls: &Calls) -> bool {
    let mut names: BTreeSet<Box<str>> = calls.names.iter().cloned().collect();
    let mut any = calls.any;
    // the objects of the value and the ones inside them, each once, in the order found
    let mut seen: BTreeSet<ObjectId> = BTreeSet::new();
    let mut objects: Vec<ObjectData> = Vec::new();
    let mut pending: Vec<ObjectId> = Vec::new();
    let mut take = |value: &Value, pending: &mut Vec<ObjectId>| {
        for one in value.known() {
            if let One::Object(id) = one
                && seen.insert(*id)
            {
                pending.push(*id);
            }
        }
    };
    take(value, &mut pending);
    while let Some(id) = pending.pop() {
        let data = world.object_data(id);
        for (_, member) in data.members.iter() {
            take(member, &mut pending);
        }
        objects.push(data);
    }
    let mut checked: BTreeSet<DefId> = BTreeSet::new();
    loop {
        let before = (any, names.len());
        for data in &objects {
            if any && !data.complete {
                return true;
            }
            let called: Vec<&str> = if any {
                data.members.iter().map(|(name, _)| name.as_ref()).collect()
            } else {
                names.iter().map(|name| name.as_ref()).collect()
            };
            let mut joined: Vec<Calls> = Vec::new();
            for name in called {
                let found = data
                    .members
                    .binary_search_by(|(member, _)| member.as_ref().cmp(name));
                let Ok(at) = found else {
                    if data.complete {
                        continue;
                    }
                    return true;
                };
                let member = &data.members[at].1;
                if member.is_open() {
                    return true;
                }
                for one in member.known() {
                    match one {
                        One::Fn(def) | One::Closure(def, _) => {
                            if !checked.insert(*def) {
                                continue;
                            }
                            let Some(flow) = world.flow(*def) else {
                                return true;
                            };
                            if flow.arrow {
                                continue;
                            }
                            let Some(uses) = &flow.this_uses else {
                                return true;
                            };
                            if !trust::uses_trusted(world, uses) {
                                return true;
                            }
                            joined.push(trust::uses_calls(world, uses));
                        }
                        One::Anon(def, index) => {
                            let arrow = world.flow(*def).and_then(|flow| {
                                flow.anons.get(*index as usize).map(|anon| anon.arrow)
                            });
                            if arrow != Some(true) {
                                return true;
                            }
                        }
                        One::AnonFunction => return true,
                        // a constructor's `this` is the new object, and a class cannot be called; an instance has no members to write before TC8
                        One::AnonArrow
                        | One::Undefined
                        | One::Object(_)
                        | One::Class(_)
                        | One::Instance(_) => {}
                    }
                }
            }
            for calls in joined {
                any |= calls.any;
                names.extend(calls.names.iter().cloned());
            }
        }
        if (any, names.len()) == before {
            return false;
        }
    }
}

/// `value` with each object in it opened: made again (`made_object`) with every member joined with unknown and `complete: false`, since the code may have
/// written any member or added one. Every other member of the value, and whether it is open, as it was, so a function is never opened by the trust rule.
/// The same object opened twice is the same object (an object is interned by its members).
fn objects_opened(world: &dyn World, value: Value) -> Value {
    let rest = Value::of(
        value
            .known()
            .iter()
            .filter(|one| !matches!(one, One::Object(_)))
            .copied(),
        value.is_open(),
    );
    let mut opened = rest;
    for one in value.known() {
        if let One::Object(id) = one {
            let members = world
                .object_data(*id)
                .members
                .iter()
                .map(|(name, member)| (name.clone(), member.join(&Value::unknown())))
                .collect();
            let object = made_object(world, members, false);
            opened = join(world, &opened, &object);
        }
    }
    opened
}

/// `value` with each anonymous function that is not an arrow written as `AnonFunction` (`08-tc4` §10, step 4d): an `Anon(def, i)` whose anon `i` of `def`'s
/// table is an arrow stays; any other (a function expression, a def with no table, no anon `i`) becomes `One::AnonFunction`, since only an arrow is known to
/// have no `this` of its own, and a function that cannot be seen is not known to be one. Nothing else changes; a value with no `Anon` is returned as it is.
/// Made before a key, a capture list or an object holds the value, which then write the remaining `Anon` as `AnonArrow` without telling the two apart.
pub(crate) fn anon_kinds(world: &dyn World, value: &Value) -> Value {
    if !value.known().iter().any(|one| matches!(one, One::Anon(..))) {
        return value.clone();
    }
    value.map(|one| match one {
        One::Anon(def, index) => {
            let arrow = world
                .flow(def)
                .and_then(|flow| flow.anons.get(index as usize).map(|anon| anon.arrow))
                .unwrap_or(false);
            if arrow { one } else { One::AnonFunction }
        }
        other => other,
    })
}

/// `value` as a key holds it (`08-tc4` §10, "Step 4c" and "Step 8-2c"; D72): **a key holds only functions, classes and objects that keep one.** `Undefined` is
/// dropped from the value, and from every member, slot and captured value it holds (it brings no call, and a default replaces it: `defaulted`); every object is
/// **reduced**; and a value that then holds no function (`Fn`, `Closure`, `Anon`, `AnonArrow`, `AnonFunction`), no class and no object is `Value::unknown()`: data,
/// `undefined`, a bare unknown and a wide value are one key (a wide value has no member to draw: the engine's answer stands, and the callee's own writes are kept beside it, so this can only add edges).
///
/// A reduced object keeps the members that, once written by `for_key` themselves (the objects inside are reduced too, and a slot's own `open` stays), can reach a
/// call (`reaches_a_call`), and drops the others; it is complete only when it was and nothing was dropped. An object that keeps no member and is not complete
/// is not kept at all: it is unknown, so the value is marked open instead. It is made again through the world's interning (`made_object`), so objects that
/// reduce to the same members are one object, and the value stays sorted and without duplicates.
///
/// Why: data cannot reach a call, so it is no reason for a context. A function called from many places with `{ duration: 12 }`, `{ duration: 40 }`, … would
/// get one context for each literal for nothing (`engine/11-tc4.md` has the numbers: 261 contexts of one function, 349 cuts at the cap of 64 in one sample).
/// This is the rule relevance has for a whole parameter (`relevance::relevant`), for the members of an object. The callee then reads the reduced object: a member
/// that was dropped reads unknown, since the object is no longer complete, which is sound (a member that was unknown reads unknown too). Only a key is reduced; the values inside a body are not.
pub(crate) fn for_key(world: &dyn World, value: &Value) -> Value {
    // a wide value has no member to draw: the engine's answer stands, as for an unknown
    if value.is_wide() {
        return Value::unknown();
    }
    let mut open = value.is_open();
    let mut reduced = Value::of(
        value
            .known()
            .iter()
            .filter(|one| !matches!(one, One::Object(_) | One::Undefined))
            .copied(),
        false,
    );
    for one in value.known() {
        if let One::Object(id) = one {
            let data = world.object_data(*id);
            let mut complete = data.complete;
            let mut members = Vec::new();
            for (name, member) in data.members.iter() {
                let member = for_key(world, member);
                if reaches_a_call(world, &member) {
                    members.push((name.clone(), member));
                } else {
                    complete = false;
                }
            }
            if members.is_empty() && !complete {
                // an object that keeps nothing and may have more is unknown
                open = true;
            } else {
                reduced = reduced.join(&made_object(world, members, complete));
            }
        }
    }
    if open {
        reduced = reduced.join(&Value::unknown());
    }
    if reduced.known().is_empty() {
        return Value::unknown();
    }
    reduced
}

/// Whether `value` can reach a call: one of its known members is a function (`Fn`, `Closure`, `Anon`, `AnonArrow`, `AnonFunction`), a class, or an
/// object that keeps at least one member when reduced. Data (no known member) cannot, nor can `Undefined` (it brings no call, D72), nor a value that is only
/// open (a bare unknown); an object that keeps nothing is data for this purpose.
///
/// Whether the value is open does not count (step 4c-fix): in the callee an unknown member and a missing member of an object that is not complete read the same,
/// unknown, so keeping the unknown member would split a key by member names for nothing (`{ count: messages.length }` at 150 cuts of one sample). What is lost is
/// `undefined` for a name the literal leaves out, which a default there would have taken; the default is then shown beside the engine's answer, which is sound.
/// An unknown-or-`save` member is kept, since `save` can be called.
fn reaches_a_call(world: &dyn World, value: &Value) -> bool {
    value.known().iter().any(|one| match one {
        One::Fn(_) | One::Closure(..) | One::Anon(..) | One::AnonArrow | One::AnonFunction => true,
        One::Undefined => false,
        // a constructor runs
        One::Class(_) => true,
        // it has methods
        One::Instance(_) => true,
        One::Object(id) => world
            .object_data(*id)
            .members
            .iter()
            .any(|(_, member)| reaches_a_call(world, member)),
    })
}

/// `value`, or an instance of the class `class` gives where the layer knows nothing of the argument (`09-tc5` §9 row 3; D69: a value before a type): only when
/// `value` is exactly unknown (no member, open, not wide) and the world knows `INSTANCES`. `class` is the type question (`World::static_class_at`), and it is
/// asked only then (step 6b): the one place that decides whether to ask.
pub(crate) fn or_static_class(
    world: &dyn World,
    value: Value,
    class: impl FnOnce() -> Option<DefId>,
) -> Value {
    if !world.knows(Caps::INSTANCES) || value != Value::unknown() {
        return value;
    }
    match class() {
        Some(class) => Value::of([One::Instance(class)], false),
        None => value,
    }
}

/// What a class field holds (`World::field_functions`): what its constructors left in it, open. Unknown when the class has no such field or it holds nothing the
/// layer knows (a certain write of what it cannot follow).
fn field_value(world: &dyn World, class: DefId, name: &str) -> Value {
    match world.field_functions(class, name) {
        Some(held) if !held.last.is_empty() => {
            Value::of(held.last.iter().map(|def| One::Fn(*def)), true)
        }
        _ => Value::unknown(),
    }
}

/// The member `name` of `value` (`08-tc4` §4): the join over its members of what each has there. An object with the name, its value; a complete one without
/// it, `undefined`; one that is not complete, unknown; `undefined`, `undefined` (reading through nothing calls nothing); any other member, unknown. A value
/// with no member (data: a string has methods) is unknown, and an open value is open.
pub(crate) fn member(world: &dyn World, value: &Value, name: &str) -> Value {
    // rule 6 (`09-return-values` §5): a member of "nothing yet" is "nothing yet"; a member of data is unknown, and that unknown would stick
    if value.is_nothing() {
        return Value::nothing();
    }
    let mut found: Option<Value> = None;
    for one in value.known() {
        let got = match one {
            One::Object(id) => {
                let data = world.object_data(*id);
                match data
                    .members
                    .binary_search_by(|(member, _)| member.as_ref().cmp(name))
                {
                    Ok(at) => data.members[at].1.clone(),
                    Err(_) if data.complete => Value::of([One::Undefined], false),
                    Err(_) => Value::unknown(),
                }
            }
            One::Undefined => Value::of([One::Undefined], false),
            // a method of the instance's class or a base (TC5 step 2): bare, since what a nested class's method captures is unknown; a signature, a library
            // member or nothing is unknown
            One::Instance(class) => match world.member(*class, name) {
                MemberOf::Def(def) => Value::of([One::Fn(def)], false),
                // a field's function is what the constructors left in it, and open: other code may write it (D75)
                MemberOf::Field(_) => field_value(world, *class, name),
                _ => Value::unknown(),
            },
            // a static member of a class is TC5's
            One::Fn(_)
            | One::Closure(..)
            | One::Anon(..)
            | One::AnonArrow
            | One::AnonFunction
            | One::Class(_) => Value::unknown(),
        };
        found = Some(match found {
            Some(so_far) => join(world, &so_far, &got),
            None => got,
        });
    }
    let found = found.unwrap_or_else(Value::unknown);
    if value.is_open() {
        join(world, &found, &Value::unknown())
    } else {
        found
    }
}

/// `x.k` that names the initializer of a class field (TC5 step 4c, `09-tc5` §9 "The table"). With the object's value closed and all instances or object literals
/// (an object literal ran no constructor), what each one's field holds (`member`); else what the declaring class's field holds, open, with what `member` gives of
/// the instances and objects the value does hold.
fn field_read(world: &dyn World, env: &Env, read: &FieldRead, below: u32, vars: Vars) -> Value {
    let object = eval_below(world, env, &read.object, below, vars);
    if object.is_nothing() {
        return Value::nothing();
    }
    let known = !object.known().is_empty()
        && object
            .known()
            .iter()
            .all(|one| matches!(one, One::Instance(_) | One::Object(_)));
    if !object.is_open() && known {
        return member(world, &object, &read.name);
    }
    let held = field_value(world, read.class, &read.name);
    let known = member(world, &object, &read.name);
    join(world, &held, &known)
}

/// The value of a def named in a body (`07-tc3` §4): the function itself, or, when the layer knows `CAPTURES` and the def is nested and needs variables from
/// around it, the function with the value each of them has **here**. Nothing captured, or nothing known of it, is the bare function.
///
/// The list is made from the sparse sides: `needs` of a def can be hundreds of variables (the compiler's `createTypeChecker`), and few of them have a value
/// here that is not unknown. So it walks what can have one, this body's own rows and the key's entries, and keeps those that are in `needs` (sorted: a binary
/// search). `Nested::intern` sorts the list.
fn function(world: &dyn World, env: &Env, def: DefId, vars: Vars) -> Value {
    if world.knows(Caps::CAPTURES) {
        let needed = world.needs(def);
        if !needed.is_empty() {
            let unknown = Value::unknown();
            let wanted = |var: &VarId| needed.binary_search(var).is_ok();
            let mut list: Vec<(VarId, Value)> = Vec::new();
            for row in env.flow.vars.iter() {
                let id = VarId {
                    def: env.def,
                    at: row.at,
                };
                if wanted(&id) {
                    let value = variable(world, env, id, vars);
                    if value != unknown {
                        list.push((id, value));
                    }
                }
            }
            // the `this` of this def, for a nested def that reads it (TC5 step 4b); a def around this one passes its own on through the loop below
            let this = VarId::this_of(env.def);
            if wanted(&this) && env.key.this != unknown {
                list.push((this, env.key.this.clone()));
            }
            for (id, value) in env.key.captured.iter() {
                if id.def != env.def && id.def.index().is_some() && wanted(id) && *value != unknown
                {
                    list.push((*id, value.clone()));
                }
            }
            let (made, cut) = world.capture(list);
            for _ in 0..cut {
                world.note(VALUE_WIDENED_DEPTH);
            }
            if let Some(captures) = made {
                return Value::of([One::Closure(def, captures)], false);
            }
        }
    }
    Value::of([One::Fn(def)], false)
}

/// The value of a variable: of a row of this body's table when the layer knows `LOCALS`; of a variable of a def around, the key's entry for it when the layer
/// knows `CAPTURES`; of a variable at the top of a file, when the layer knows `MODULES`, the world's answer (`World::module_value`) from a function, and unknown
/// from a file's own code (one module's value does not read another's: counted `module_reads_module`) unless files read files (`World::files_read_files`, step
/// 6, off by default); unknown otherwise (with the bit off the layer is the one before it, which had no value for that name).
fn variable(world: &dyn World, env: &Env, id: VarId, vars: Vars) -> Value {
    if id.def == env.def {
        if !world.knows(Caps::LOCALS) {
            return Value::unknown();
        }
        return match env.flow.var_index(id.at) {
            Some(row) => as_read(world, Some(id), row_of(world, env, row, vars)),
            None => Value::unknown(),
        };
    }
    if world.knows(Caps::CAPTURES) && id.def.index().is_some() {
        let value = env
            .key
            .captured
            .binary_search_by_key(&id, |(var, _)| *var)
            .map_or_else(|_| Value::unknown(), |at| env.key.captured[at].1.clone());
        return as_read(world, Some(id), value);
    }
    if world.knows(Caps::MODULES) && id.def.index().is_none() {
        if env.def.index().is_some() || world.files_read_files() {
            return as_read(world, Some(id), world.module_value(id));
        }
        world.note(MODULE_READS_MODULE);
    }
    Value::unknown()
}

/// The value of every row of `env`'s table, solved the first time and kept for the walk (`Env::vars`): what a file's own code gives back with `Caps::FILES` (`calls::file_rows`).
pub(crate) fn variables(world: &dyn World, env: &Env) -> Arc<[Value]> {
    env.vars
        .get_or_init(|| solve(world, env))
        .iter()
        .cloned()
        .collect()
}

/// The value of row `row` of the table: the settled one, or the current round's.
fn row_of(world: &dyn World, env: &Env, row: usize, vars: Vars) -> Value {
    match vars {
        Vars::Solved => {
            if let Some(solved) = env.vars.get() {
                return solved[row].clone();
            }
            // asked from inside `solve` (a call's targets are resolved in the middle of a round, and resolving reads the callee's variables): the round's value.
            // `get_or_init` on the cell being filled would panic (std: "reentrant init").
            if env.solving.get() {
                return env.partial.borrow()[row].clone();
            }
            env.vars.get_or_init(|| solve(world, env))[row].clone()
        }
        Vars::Current(current) => current[row].clone(),
    }
}

/// What was passed for parameter `index` in this context, before the body writes it: unknown for a rest parameter (checked first); for a parameter that
/// cannot hold a function (`capable` is false), `as_data_typed` of its slot (D69: a function or an object a cast handed it is known, anything else is data), its
/// default not read; otherwise what the key holds for it, unknown for a slot the key does not list. Where nothing may have been passed (the key holds
/// `Undefined`, or is open) and there is a default, the default's value takes `Undefined`'s place.
fn passed(world: &dyn World, env: &Env, index: u32, vars: Vars) -> Value {
    let Some(row) = env.flow.params.get(index as usize) else {
        return Value::unknown();
    };
    if row.rest {
        return Value::unknown();
    }
    // a key lists no trailing unknowns (`KeyData::normal`), so a slot it does not list is unknown
    let passed = env
        .key
        .params
        .get(index as usize)
        .cloned()
        .unwrap_or_else(Value::unknown);
    if !row.capable {
        return as_data_typed(world, &passed);
    }
    match &row.default {
        Some(default) => defaulted(world, passed, || {
            eval_below(world, env, default, index, vars)
        }),
        None => passed,
    }
}

/// What a place declared as data keeps of a value (D69, `08-tc4` §10, step 4e: a value before a type): its functions (`Fn`, `Closure`, `Anon`, `AnonArrow`,
/// `AnonFunction`) and its classes (`Class`) as they are and its objects **opened** (`objects_opened`), the whole closed (`One::kept_by_data`); `Value::data()` when it holds none of these. The type says only
/// that what is unknown is data, so a function that reached the place through a cast is still the function.
///
/// The objects are opened because the trust rule (`as_read`, `trust`) never followed a data-typed place: a write through it (`s.k = f`) would not be seen, so
/// no member of an object it holds can be trusted. `Undefined` is dropped: a data-typed place that was not given a value is data.
pub(crate) fn as_data_typed(world: &dyn World, value: &Value) -> Value {
    let kept = Value::of(
        value
            .known()
            .iter()
            .copied()
            .filter(|one| one.kept_by_data()),
        false,
    );
    objects_opened(world, kept)
}

/// The value of parameter `index` in this context. A parameter the body writes holds what was passed **and** what the body assigns: its row of the table when
/// the layer knows `LOCALS` (`row_value` starts it from `passed`); before that, what was passed joined with unknown (TC2).
///
/// A named parameter is read through the trust rule (`as_read`); a pattern parameter never is: its elements are read at the entry, before any code of the body
/// runs (`08-tc4` §10, step 3).
fn param(world: &dyn World, env: &Env, index: u32, vars: Vars) -> Value {
    let value = param_value(world, env, index, vars);
    match env.flow.params.get(index as usize) {
        Some(row) if row.named => {
            let var = env.flow.param_var(index).map(|row| VarId {
                def: env.def,
                at: env.flow.vars[row].at,
            });
            as_read(world, var, value)
        }
        _ => value,
    }
}

/// `param` before the trust rule.
fn param_value(world: &dyn World, env: &Env, index: u32, vars: Vars) -> Value {
    let Some(row) = env.flow.params.get(index as usize) else {
        return Value::unknown();
    };
    if !row.assigned {
        return passed(world, env, index, vars);
    }
    if world.knows(Caps::LOCALS)
        && let Some(var) = env.flow.param_var(index)
    {
        return row_of(world, env, var, vars);
    }
    join(world, &passed(world, env, index, vars), &Value::unknown())
}

/// The value of row `i` of the table, given the values `current` of all the rows: what a parameter was passed, or nothing for a local, joined with the value
/// of every expression assigned to it, and with unknown when a write is not read (`open`). A row that cannot hold a function (`capable` is false) keeps of
/// that only what `as_data_typed` keeps (D69, step 4e-b): the functions and objects it was given, closed; data when it was given none, whatever else is written.
fn row_value(world: &dyn World, env: &Env, i: usize, current: &[Value]) -> Value {
    let row = &env.flow.vars[i];
    let mut value = match row.param {
        Some(index) => passed(world, env, index, Vars::Current(current)),
        // a local starts at "nothing yet", the identity of the join of what is written to it; with nothing written to it, it holds nothing callable: data
        None if row.assigned.is_empty() => Value::data(),
        None => Value::nothing(),
    };
    for assigned in &row.assigned {
        let written = eval_below(world, env, assigned, u32::MAX, Vars::Current(current));
        value = join(world, &value, &written);
    }
    if !row.capable {
        return as_data_typed(world, &value);
    }
    if row.open {
        value = join(world, &value, &Value::unknown());
    }
    value
}

/// The rows of the table that row `i` reads, sorted: what evaluating the row asks of `current`. An `Expr::Var` of this body with a row; an `Expr::Param` of a
/// parameter the body writes (it reads that parameter's row: `param_value`); a def named in it (`Expr::Def`) reads the rows of this body that the def needs
/// (`function` captures their values here). For a parameter's row, the same in the parameter's default (`passed`). Every form is entered, objects or not: this
/// is only an order to solve the rows in.
fn reads_of_row(world: &dyn World, env: &Env, i: usize) -> Vec<usize> {
    let row = &env.flow.vars[i];
    let captures = world.knows(Caps::CAPTURES);
    let mut found: BTreeSet<usize> = BTreeSet::new();
    // the sites a call in the row names: resolving one reads the variables of its callee, its receiver and its arguments (`walk::resolve`), so the row reads
    // them too (TC6 step 4). In a `RefCell` because the closure below pushes to it while the loop after it pops.
    let calls: std::cell::RefCell<Vec<usize>> = std::cell::RefCell::new(Vec::new());
    let mut each = |expr: &Expr| match expr {
        Expr::Call(site) if world.knows(Caps::RETURNS) => calls.borrow_mut().push(*site as usize),
        Expr::Var(id) if id.def == env.def => {
            found.extend(env.flow.var_index(id.at));
        }
        Expr::Param(index) => {
            if env
                .flow
                .params
                .get(*index as usize)
                .is_some_and(|param| param.assigned)
            {
                found.extend(env.flow.param_var(*index));
            }
        }
        Expr::Def(def) if captures => {
            for id in world.needs(*def).iter().filter(|id| id.def == env.def) {
                found.extend(env.flow.var_index(id.at));
            }
        }
        // kept for parity with `Def` (a field read names its initializer, review 3.4); no row needs the order today
        Expr::Field(read) if captures => {
            for id in world.needs(read.init).iter().filter(|id| id.def == env.def) {
                found.extend(env.flow.var_index(id.at));
            }
        }
        _ => {}
    };
    for assigned in &row.assigned {
        each_in(assigned, Reads::ALL, &mut each);
    }
    if let Some(index) = row.param
        && let Some(default) = env
            .flow
            .params
            .get(index as usize)
            .and_then(|param| param.default.as_ref())
    {
        each_in(default, Reads::ALL, &mut each);
    }
    let mut seen: BTreeSet<usize> = BTreeSet::new();
    loop {
        let Some(site) = calls.borrow_mut().pop() else {
            break;
        };
        if !seen.insert(site) {
            continue;
        }
        let Some(flow) = env.flow.sites.get(site) else {
            continue;
        };
        each_in(&flow.callee, Reads::ALL, &mut each);
        if let Some(receiver) = &flow.receiver {
            each_in(&receiver.expr, Reads::ALL, &mut each);
        }
        for arg in flow.args.iter().flatten() {
            each_in(&arg.value, Reads::ALL, &mut each);
        }
    }
    found.into_iter().collect()
}

/// The strongly connected components of "row reads row" (`reads[i]` are the rows `i` reads), each component after every component it reads, rows of a component
/// sorted. Tarjan's algorithm, written with a stack of its own: a body can have thousands of rows, and a recursion that deep would overflow the thread's. Rows are
/// visited in index order and reads in sorted order, so the order of the components is the same on every run.
fn components(reads: &[Vec<usize>]) -> Vec<Vec<usize>> {
    const NONE: usize = usize::MAX;
    let rows = reads.len();
    let mut order = vec![NONE; rows];
    let mut low = vec![0usize; rows];
    let mut on_stack = vec![false; rows];
    let mut stack: Vec<usize> = Vec::new();
    // the rows being visited, each with the place of the next read to follow
    let mut path: Vec<(usize, usize)> = Vec::new();
    let mut found: Vec<Vec<usize>> = Vec::new();
    let mut next = 0;
    let mut enter = |row: usize,
                     order: &mut Vec<usize>,
                     low: &mut Vec<usize>,
                     stack: &mut Vec<usize>,
                     on_stack: &mut Vec<bool>| {
        order[row] = next;
        low[row] = next;
        next += 1;
        stack.push(row);
        on_stack[row] = true;
    };
    for root in 0..rows {
        if order[root] != NONE {
            continue;
        }
        enter(root, &mut order, &mut low, &mut stack, &mut on_stack);
        path.push((root, 0));
        while let Some(&(row, at)) = path.last() {
            if let Some(&read) = reads[row].get(at) {
                if let Some(top) = path.last_mut() {
                    top.1 = at + 1;
                }
                if order[read] == NONE {
                    enter(read, &mut order, &mut low, &mut stack, &mut on_stack);
                    path.push((read, 0));
                } else if on_stack[read] {
                    low[row] = low[row].min(order[read]);
                }
                continue;
            }
            path.pop();
            if low[row] == order[row] {
                let mut members = Vec::new();
                while let Some(member) = stack.pop() {
                    on_stack[member] = false;
                    members.push(member);
                    if member == row {
                        break;
                    }
                }
                members.sort_unstable();
                found.push(members);
            }
            if let Some(&(parent, _)) = path.last() {
                low[parent] = low[parent].min(low[row]);
            }
        }
    }
    found
}

/// The value of every row of the table (`07-tc3` §3), solved **in the order of their reads**: the rows are split into the strongly connected components of "row
/// reads row" (`reads_of_row`) and each component is solved after every component it reads.
///
/// A row that is alone in its component and does not read itself is evaluated **once**, from the rows settled before it (`row_value`).
///
/// Any other component iterates: start its rows from data, the empty closed value (nothing can be there), and compute each row from the last round's values
/// until a round changes nothing. Values only grow, so this ends, and what it ends at is the least value that satisfies the rows. Past `MAX_ROUNDS` rounds
/// the component does not settle, and the whole body is opened instead (every row joined with unknown), and `variable_rounds_capped` says so, once. Each round
/// joins the last round's value in, so the rounds grow whatever the rows do (see the comment in the loop). The rounds are quiet: one last pass of the
/// component's rows with the real world gives the answer and says what there is to say once (`value_widened_set`), however many rounds it took. A single row
/// needs no last pass: it is evaluated with the real world the one time.
///
/// Why in this order. A row read through a row that has not been computed yet sees data, and a member of data is unknown (a string's `trim` is a function, so
/// reading it as nothing would drop a call). The old loop started every row at data and kept it through the round join: `const o = opts; const { onDone } = o`,
/// written `onDone`, `o`, `opts`, read `onDone` open in the first round and kept it open, although every name is trusted. Solving what a row reads first leaves
/// no row read before it has its value, except inside a cycle, where the values really are the least answer of all of its rows together. For values of
/// functions the answer is the same as before, since only a read through a member depends on the order.
fn solve(world: &dyn World, env: &Env) -> Box<[Value]> {
    let _origin = crate::probe::scope("variable row");
    let rows = env.flow.vars.len();
    let quiet = Quiet(world);
    // a read of a variable made from inside the solve (`row_of`) sees `env.partial`, which every write below is copied to; put back when `solve` ends
    let _solving = Solving::start(env, rows);
    let reads: Vec<Vec<usize>> = (0..rows).map(|i| reads_of_row(world, env, i)).collect();
    // every row starts at "nothing yet" (rule 6 inside one body, `09-return-values` §5): a member of a row not computed yet is nothing yet, and a member of data
    // would be unknown, which a value that only grows could never leave
    let mut current: Vec<Value> = vec![Value::nothing(); rows];
    let mut capped = false;
    for component in components(&reads) {
        if let [row] = component[..]
            && !reads[row].contains(&row)
        {
            current[row] = row_value(world, env, row, &current);
            env.publish(row, &current[row]);
            continue;
        }
        let mut settled = false;
        for _ in 0..MAX_ROUNDS {
            // each round keeps what the last had: every row of TC2 and TC3 step 2 only grows from round to round, so this changes none of them, but the depth cut
            // of a closure (`captures`) writes a deeper one as its bare function, which is not growth, and a def that captures a variable that holds itself would
            // then swap between two values for ever
            let next: Vec<Value> = component
                .iter()
                .map(|&i| join(&quiet, &current[i], &row_value(&quiet, env, i, &current)))
                .collect();
            let same = component
                .iter()
                .zip(&next)
                .all(|(&i, value)| current[i] == *value);
            for (&i, value) in component.iter().zip(next) {
                env.publish(i, &value);
                current[i] = value;
            }
            if same {
                settled = true;
                break;
            }
        }
        if !settled {
            for &i in &component {
                current[i] = current[i].join(&Value::unknown());
                env.publish(i, &current[i]);
            }
            if !capped {
                world.note(VARIABLE_ROUNDS_CAPPED);
            }
            capped = true;
        }
        let last: Vec<Value> = component
            .iter()
            .map(|&i| join(world, &current[i], &row_value(world, env, i, &current)))
            .collect();
        for (&i, value) in component.iter().zip(last) {
            env.publish(i, &value);
            current[i] = value;
        }
    }
    // a body that did not settle is open in every row, whatever the last pass says
    if capped {
        for value in &mut current {
            *value = value.join(&Value::unknown());
        }
    }
    current.into()
}

/// `env` is being solved while this lives (`Env::solving`); the rows' partial values are dropped when it ends.
///
/// > 🦀 A guard is a value whose `Drop` runs when it goes out of scope, however the function ends (a `return`, or a panic that unwinds): the flag cannot be left
/// > set by mistake.
struct Solving<'e>(&'e Env);

impl<'e> Solving<'e> {
    fn start(env: &'e Env, rows: usize) -> Solving<'e> {
        *env.partial.borrow_mut() = vec![Value::nothing(); rows];
        env.solving.set(true);
        Solving(env)
    }
}

impl Drop for Solving<'_> {
    fn drop(&mut self) {
        self.0.solving.set(false);
        self.0.partial.borrow_mut().clear();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::{BTreeMap, HashMap, HashSet};

    use super::*;
    use crate::flow::{Param, Uses, Var};
    use crate::key::KeyData;
    use crate::nested::Nested;
    use crate::value::MAX_SET;

    /// A `World` answered by hand: a table per def, looked up, how many times a join passed the cap (a `Cell`, since `widened` takes `&self`), the bits the
    /// layer knows, and the counters noted.
    struct ByHand {
        flows: HashMap<DefId, Arc<Flow>>,
        widened: Cell<u32>,
        caps: Caps,
        notes: RefCell<BTreeMap<&'static str, u32>>,
        nested: RefCell<Nested>,
        /// How many times an object was asked for (`World::object`): one per object literal evaluated, so a test can count the rounds of `solve`.
        made: Cell<u32>,
        /// What `module_value` answers, by variable; unknown for one not listed.
        modules: HashMap<VarId, Value>,
        /// The variables `trust` says no to; every other is trusted.
        untrusted: RefCell<HashSet<VarId>>,
        /// How many times `trust` was asked.
        trust_asked: Cell<u32>,
        /// The methods `trust` says are called on a variable; none for one not listed.
        called: RefCell<HashMap<VarId, Calls>>,
        /// Objects that were not interned, so their members keep what interning would change (an `Anon` is written `AnonArrow` there); asked before `nested`.
        raw: RefCell<HashMap<ObjectId, ObjectData>>,
        /// What `call_targets` answers, by site: `None` for a site being resolved. A site not listed answers one unknown target.
        calls: HashMap<usize, Option<Vec<CallTarget>>>,
        /// What `returns` answers, by context; unknown for one not listed.
        returned: HashMap<(DefId, KeyId), Value>,
    }

    impl World for ByHand {
        fn flow(&self, def: DefId) -> Option<Arc<Flow>> {
            self.flows.get(&def).map(Arc::clone)
        }

        fn widened(&self) {
            self.widened.set(self.widened.get() + 1);
        }

        fn knows(&self, caps: Caps) -> bool {
            self.caps.contains(caps)
        }

        fn note(&self, key: &'static str) {
            *self.notes.borrow_mut().entry(key).or_default() += 1;
        }

        fn needs(&self, def: DefId) -> Arc<[VarId]> {
            Arc::from(crate::needs::needs(self, def))
        }

        fn needs_known(&self, _def: DefId) -> Option<Arc<[VarId]>> {
            None
        }

        fn relevant(&self, def: DefId) -> Arc<[bool]> {
            Arc::from(crate::relevance::relevant(self, def))
        }

        fn trust(&self, var: VarId) -> Trust {
            self.trust_asked.set(self.trust_asked.get() + 1);
            Trust {
                trusted: !self.untrusted.borrow().contains(&var),
                calls: Arc::new(self.called.borrow().get(&var).cloned().unwrap_or_default()),
            }
        }

        fn trust_known(&self, _var: VarId) -> Option<Trust> {
            None
        }

        fn capture(&self, list: Vec<(VarId, Value)>) -> (Option<Captures>, u32) {
            self.nested.borrow_mut().intern(list)
        }

        fn captured(&self, captures: Captures) -> CaptureList {
            self.nested.borrow().get(captures).into()
        }

        fn object(
            &self,
            members: Vec<(Box<str>, Value)>,
            complete: bool,
        ) -> (Option<ObjectId>, u32) {
            self.made.set(self.made.get() + 1);
            self.nested.borrow_mut().intern_object(members, complete)
        }

        fn object_data(&self, id: ObjectId) -> ObjectData {
            if let Some(raw) = self.raw.borrow().get(&id) {
                return raw.clone();
            }
            self.nested.borrow().object(id).clone()
        }

        fn module_value(&self, var: VarId) -> Value {
            self.modules
                .get(&var)
                .cloned()
                .unwrap_or_else(Value::unknown)
        }

        fn member(&self, _class: DefId, _name: &str) -> MemberOf {
            MemberOf::Nothing
        }

        fn bases(&self, class: DefId) -> Arc<[DefId]> {
            Arc::from([class])
        }

        fn field_functions(
            &self,
            _class: DefId,
            _name: &str,
        ) -> Option<Arc<crate::flow::FieldFunctions>> {
            None
        }

        fn static_class_at(
            &self,
            _def: DefId,
            _site_index: usize,
            _slot: crate::flow::Slot,
            _value: &Expr,
        ) -> Option<DefId> {
            None
        }

        fn returns(&self, def: DefId, key: KeyId) -> Value {
            self.returned
                .get(&(def, key))
                .cloned()
                .unwrap_or_else(Value::unknown)
        }

        fn call_targets(&self, _env: &Env, site: usize) -> Option<Arc<[CallTarget]>> {
            match self.calls.get(&site) {
                Some(Some(targets)) => Some(targets.as_slice().into()),
                Some(None) => None,
                None => Some(Arc::from([CallTarget::Unknown])),
            }
        }
    }

    fn d(index: u32) -> DefId {
        DefId::new(0, 0, Some(index))
    }

    fn func(index: u32) -> Value {
        Value::of([One::Fn(d(index))], false)
    }

    fn undefined() -> Value {
        Value::of([One::Undefined], false)
    }

    /// A named, capable parameter.
    fn row(rest: bool, default: Option<Expr>, assigned: bool) -> Param {
        Param {
            rest,
            named: true,
            default,
            assigned,
            capable: true,
            uses: Default::default(),
        }
    }

    /// An env over a table of these parameters and nothing else, for the body of `d(9)`, under a key that holds these values.
    fn env(rows: Vec<Param>, key: Vec<Value>) -> Env {
        env_with_vars(rows, key, vec![])
    }

    /// `env`, and these rows of variables.
    fn env_with_vars(rows: Vec<Param>, key: Vec<Value>, vars: Vec<Var>) -> Env {
        Env::new(
            Arc::new(Flow {
                params: rows.into(),
                sites: Box::new([]),
                anons: Box::new([]),
                handed: Box::new([]),
                unhandled: 0,
                vars: vars.into(),
                unmodelled: 0,
                around: None,
                this_uses: None,
                arrow: false,
                returns: crate::flow::Returns::Unknown,
            }),
            d(9),
            KeyData {
                params: key.into(),
                this: Value::unknown(),
                captured: Box::new([]),
            },
        )
    }

    /// The world is not asked in this step; a hand-made one answers, so it is a world a test can use. It knows `PARAMS` and `LOCALS`.
    fn world(env: &Env) -> ByHand {
        world_knowing(env, Caps::PARAMS | Caps::LOCALS)
    }

    fn world_knowing(env: &Env, caps: Caps) -> ByHand {
        let world = ByHand {
            flows: HashMap::from([(env.def, Arc::clone(&env.flow))]),
            widened: Cell::new(0),
            caps,
            notes: RefCell::new(BTreeMap::new()),
            nested: RefCell::new(Nested::new()),
            made: Cell::new(0),
            modules: HashMap::new(),
            untrusted: RefCell::new(HashSet::new()),
            trust_asked: Cell::new(0),
            called: RefCell::new(HashMap::new()),
            raw: RefCell::new(HashMap::new()),
            calls: HashMap::new(),
            returned: HashMap::new(),
        };
        assert!(world.flow(env.def).is_some());
        assert!(world.flow(DefId::new(0, 0, None)).is_none());
        world
    }

    /// An env whose table has one site, `callee()`, and the layer on: `Expr::Call(0)` is that site's value.
    fn env_with_call(callee: Expr) -> Env {
        env_with_calls(vec![callee])
    }

    /// An env whose table has one site for each callee, in order: `Expr::Call(i)` is the value of site `i`.
    fn env_with_calls(callees: Vec<Expr>) -> Env {
        Env::new(
            Arc::new(Flow {
                params: Box::new([]),
                sites: callees
                    .into_iter()
                    .map(|callee| crate::flow::SiteFlow {
                        span: typescript_syntax::Span::new(0, 0),
                        kind: crate::flow::FlowKind::Call,
                        callee,
                        receiver: None,
                        args: Some(Box::new([])),
                        anon: None,
                    })
                    .collect(),
                anons: Box::new([]),
                handed: Box::new([]),
                unhandled: 0,
                vars: Box::new([]),
                unmodelled: 0,
                around: None,
                this_uses: None,
                arrow: false,
                returns: crate::flow::Returns::Unknown,
            }),
            d(9),
            KeyData {
                params: Box::new([]),
                this: Value::unknown(),
                captured: Box::new([]),
            },
        )
    }

    fn with_returns() -> Caps {
        Caps::PARAMS | Caps::LOCALS | Caps::INSTANCES | Caps::RETURNS
    }

    #[test]
    fn a_call_is_what_its_callee_returns() {
        let env = env_with_call(Expr::Def(d(1)));
        let mut world = world_knowing(&env, with_returns());
        world
            .calls
            .insert(0, Some(vec![CallTarget::Call(d(1), KeyId::OPEN)]));
        world
            .returned
            .insert((d(1), KeyId::OPEN), Value::of([One::Fn(d(2))], false));
        assert_eq!(
            eval(&world, &env, &Expr::Call(0)),
            Value::of([One::Fn(d(2))], false)
        );
    }

    #[test]
    fn a_call_joins_what_each_target_returns_and_a_construction_is_an_instance() {
        let env = env_with_call(Expr::Def(d(1)));
        let mut world = world_knowing(&env, with_returns());
        world.calls.insert(
            0,
            Some(vec![
                CallTarget::Call(d(1), KeyId::OPEN),
                CallTarget::Construct(d(3)),
            ]),
        );
        world
            .returned
            .insert((d(1), KeyId::OPEN), Value::of([One::Fn(d(2))], false));
        assert_eq!(
            eval(&world, &env, &Expr::Call(0)),
            Value::of([One::Fn(d(2)), One::Instance(d(3))], false)
        );
    }

    /// The case of `let x = f; x = x();`: the site is asked for while it is being resolved. It reads as "nothing yet": its own value, and not unknown, which a
    /// value that only grows could never leave (`09-return-values` §5 rule 6, §11.1).
    #[test]
    fn a_site_being_resolved_reads_as_nothing_yet() {
        let env = env_with_call(Expr::Def(d(1)));
        let mut world = world_knowing(&env, with_returns());
        world.calls.insert(0, None);
        assert_eq!(eval(&world, &env, &Expr::Call(0)), Value::nothing());
    }

    /// The expression `Call(0)` of a world where site 0 is being resolved: "nothing yet", the input of every arm below.
    fn nothing_yet() -> (Env, ByHand) {
        let env = env_with_calls(vec![Expr::Def(d(1)), Expr::Call(0)]);
        let mut world = world_knowing(&env, with_returns() | Caps::OBJECTS);
        world.calls.insert(0, None);
        (env, world)
    }

    /// Rule 6 (`09-return-values` §5): every arm whose input is "nothing yet" answers "nothing yet", and a member of data stays unknown.
    #[test]
    fn every_arm_reading_nothing_yet_answers_nothing_yet() {
        let (env, world) = nothing_yet();
        let of = |expr: Expr| eval(&world, &env, &expr);
        let nothing = || Box::new(Expr::Call(0));
        assert_eq!(of(Expr::Call(0)), Value::nothing());
        // a member, an omission
        assert_eq!(of(Expr::Member(nothing(), "k".into())), Value::nothing());
        assert_eq!(
            of(Expr::Omit(nothing(), Box::new(["k".into()]))),
            Value::nothing()
        );
        // a field read
        let field = FieldRead {
            object: Expr::Call(0),
            name: "k".into(),
            class: d(5),
            init: d(6),
        };
        assert_eq!(of(Expr::Field(Box::new(field))), Value::nothing());
        // a call of it: site 1's callee is site 0
        assert_eq!(of(Expr::Call(1)), Value::nothing());
        // `new` of it
        assert_eq!(of(Expr::New(nothing())), Value::nothing());
        // a default of it, whatever the default is
        assert_eq!(
            of(Expr::Default(nothing(), Box::new(Expr::Unknown))),
            Value::nothing()
        );
        // a join with it is the other side, data and unknown included
        assert_eq!(
            of(Expr::OneOf(Box::new([Expr::Call(0), Expr::Data]))),
            Value::data()
        );
        assert_eq!(
            of(Expr::OneOf(Box::new([Expr::Call(0), Expr::Unknown]))),
            Value::unknown()
        );
        // and a member of data stays unknown (a string has methods)
        assert_eq!(
            of(Expr::Member(Box::new(Expr::Data), "k".into())),
            Value::unknown()
        );
    }

    /// The round trip of a cycle: a context is "nothing yet" at round 0 and `{leaf}` after; read through a member the value ends closed, and with nothing
    /// unknown beside it (a member of data would have been unknown, and it would have stayed).
    #[test]
    fn a_value_that_is_nothing_yet_and_then_an_object_ends_closed_through_a_member() {
        let env = env_with_call(Expr::Def(d(1)));
        let mut world = world_knowing(&env, with_returns() | Caps::OBJECTS);
        world
            .calls
            .insert(0, Some(vec![CallTarget::Call(d(1), KeyId::OPEN)]));
        let read = Expr::Member(Box::new(Expr::Call(0)), "inner".into());
        // round 0: the callee's value so far
        world.returned.insert((d(1), KeyId::OPEN), Value::nothing());
        let first = eval(&world, &env, &read);
        assert_eq!(first, Value::nothing());
        // after: an object whose `inner` is a function, joined with what round 0 gave
        let leaf = Value::of([One::Fn(d(2))], false);
        let object = object_of(&world, vec![("inner", leaf.clone())], true);
        world.returned.insert((d(1), KeyId::OPEN), object);
        let second = eval(&world, &env, &read);
        assert_eq!(second, leaf);
        assert_eq!(first.join(&second), leaf);
        assert!(!second.is_open());
    }

    /// A target nothing can be read from: data when the callee is itself "nothing yet" (`a()()` while `a()` is), unknown otherwise.
    #[test]
    fn an_unread_target_is_data_at_a_callee_that_is_data_and_unknown_otherwise() {
        let world_of = |callee: Expr| {
            let env = env_with_call(callee);
            let world = world_knowing(&env, with_returns());
            (env, world)
        };
        let (env, world) = world_of(Expr::Data);
        assert_eq!(eval(&world, &env, &Expr::Call(0)), Value::data());
        let (env, world) = world_of(Expr::Unknown);
        assert_eq!(eval(&world, &env, &Expr::Call(0)), Value::unknown());
        // no target at all
        let (env, mut world) = world_of(Expr::Data);
        world.calls.insert(0, Some(vec![]));
        assert_eq!(eval(&world, &env, &Expr::Call(0)), Value::data());
    }

    #[test]
    fn a_call_is_unknown_with_the_returns_bit_off() {
        let env = env_with_call(Expr::Def(d(1)));
        let mut world = world_knowing(&env, Caps::PARAMS | Caps::LOCALS);
        world
            .calls
            .insert(0, Some(vec![CallTarget::Call(d(1), KeyId::OPEN)]));
        world
            .returned
            .insert((d(1), KeyId::OPEN), Value::of([One::Fn(d(2))], false));
        assert_eq!(eval(&world, &env, &Expr::Call(0)), Value::unknown());
    }

    /// A table of `d(index)` with these anonymous functions (`true` for an arrow), and nothing else.
    fn with_anons(arrows: &[bool]) -> Arc<Flow> {
        Arc::new(Flow {
            params: Box::new([]),
            sites: Box::new([]),
            anons: arrows
                .iter()
                .map(|&arrow| crate::flow::AnonFlow {
                    span: typescript_syntax::Span::new(0, 0),
                    arrow,
                })
                .collect(),
            handed: Box::new([]),
            unhandled: 0,
            vars: Box::new([]),
            unmodelled: 0,
            around: None,
            this_uses: None,
            arrow: false,
            returns: crate::flow::Returns::Unknown,
        })
    }

    #[test]
    fn anon_kinds_tell_an_arrow_from_a_function() {
        let env = env(vec![], vec![]);
        // `d(9)` is `env`'s own def, with no anonymous function; `d(3)` has an arrow then a function expression; `d(4)` has no table
        let world = world_with(&env, vec![(d(3), with_anons(&[true, false]))], all_caps());
        let held = |ones: &[One], open: bool| Value::of(ones.iter().copied(), open);
        let arrow = One::Anon(d(3), 0);
        let function = One::Anon(d(3), 1);
        assert_eq!(
            anon_kinds(&world, &held(&[arrow], false)),
            held(&[arrow], false)
        );
        assert_eq!(
            anon_kinds(&world, &held(&[function], false)),
            held(&[One::AnonFunction], false)
        );
        // a def with no table, and an anon number its table has not: not known to be an arrow
        assert_eq!(
            anon_kinds(&world, &held(&[One::Anon(d(4), 0)], false)),
            held(&[One::AnonFunction], false)
        );
        assert_eq!(
            anon_kinds(&world, &held(&[One::Anon(d(3), 2)], false)),
            held(&[One::AnonFunction], false)
        );
        // an arrow and a function expression side by side: only the function changes, and the value stays open
        assert_eq!(
            anon_kinds(&world, &held(&[arrow, function, One::Fn(d(1))], true)),
            held(&[arrow, One::AnonFunction, One::Fn(d(1))], true)
        );
        // a value with no `Anon` is returned as it is
        for value in [
            held(&[One::Fn(d(1)), One::Undefined], false),
            Value::unknown(),
            Value::data(),
            Value::wide(),
        ] {
            assert_eq!(anon_kinds(&world, &value), value);
        }
    }

    #[test]
    fn each_expression_has_its_value() {
        let env = env(vec![], vec![]);
        let world = world(&env);
        let of = |expr: Expr| eval(&world, &env, &expr);
        assert_eq!(of(Expr::Unknown), Value::unknown());
        assert_eq!(of(Expr::Data), Value::data());
        assert_eq!(of(Expr::Def(d(1))), func(1));
        assert_eq!(of(Expr::Anon(2)), Value::of([One::Anon(d(9), 2)], false));
        assert_eq!(
            of(Expr::OneOf([Expr::Def(d(1)), Expr::Data].into())),
            func(1)
        );
        assert_eq!(
            of(Expr::OneOf([Expr::Def(d(1)), Expr::Unknown].into())),
            Value::of([One::Fn(d(1))], true)
        );
        assert_eq!(
            of(Expr::OneOf([Expr::Def(d(1)), Expr::Def(d(2))].into())),
            Value::of([One::Fn(d(1)), One::Fn(d(2))], false)
        );
        assert_eq!(of(Expr::Param(0)), Value::unknown());
    }

    #[test]
    fn a_parameter_is_what_its_key_holds() {
        let rows = || {
            vec![
                row(false, None, false),
                row(true, None, false),
                row(false, None, true),
            ]
        };
        let held = env(rows(), vec![func(1), func(2), func(3)]);
        let world_held = world(&held);
        let at = |env: &Env, world: &ByHand, index: u32| eval(world, env, &Expr::Param(index));
        assert_eq!(at(&held, &world_held, 0), func(1));
        // a rest parameter is unknown, whatever the key holds
        assert_eq!(at(&held, &world_held, 1), Value::unknown());
        // the body writes the third
        assert_eq!(at(&held, &world_held, 2), Value::of([One::Fn(d(3))], true));
        // the open key: every slot is unknown
        let open = env(rows(), vec![]);
        let world_open = world(&open);
        assert_eq!(at(&open, &world_open, 0), Value::unknown());
        assert_eq!(at(&open, &world_open, 2), Value::unknown());
        let wide = env(rows(), vec![Value::wide()]);
        let world_wide = world(&wide);
        assert_eq!(at(&wide, &world_wide, 0), Value::wide());
        // no such row
        assert_eq!(at(&held, &world_held, 7), Value::unknown());
    }

    #[test]
    fn a_parameter_that_cannot_hold_a_function_is_data() {
        // struct update syntax (`..base`): every field not named is copied from `base`
        let not_capable = Param {
            capable: false,
            ..row(false, None, false)
        };
        // the key holds nothing for it (an open key, or a caller that passed data: `bind` keeps such a slot unknown)
        let env = env(vec![not_capable], vec![Value::unknown()]);
        let world = world(&env);
        assert_eq!(eval(&world, &env, &Expr::Param(0)), Value::data());
        // data joined with a function is that function, closed
        let joined = Expr::OneOf([Expr::Param(0), Expr::Def(d(2))].into());
        assert_eq!(eval(&world, &env, &joined), func(2));
    }

    #[test]
    fn a_data_typed_parameter_holds_what_it_is_passed() {
        let not_capable = |default: Option<Expr>| Param {
            capable: false,
            default,
            ..row(false, None, false)
        };
        let base = env(vec![not_capable(None)], vec![]);
        let world = world_knowing(&base, objects_on());
        let (made, _) = world.object(vec![("f".into(), func(1))], true);
        let object = made.unwrap();
        let passed_in = |param: Param, key: Vec<Value>| {
            let env = env(vec![param], key);
            passed(&world, &env, 0, Vars::Solved)
        };
        // a function a cast handed it stays, closed
        assert_eq!(passed_in(not_capable(None), vec![func(1)]), func(1));
        // an open key lists nothing for it: data
        assert_eq!(passed_in(not_capable(None), vec![]), Value::data());
        // an object stays, opened and no longer complete: its member holds the function and anything else
        let got = passed_in(
            not_capable(None),
            vec![Value::of([One::Object(object)], false)],
        );
        assert_eq!(
            members_of(&world, &got),
            (vec![("f".to_owned(), opened(func(1)))], false)
        );
        // the default is not read: not for a function passed, and not where the key holds only `undefined`
        let with_default = || not_capable(Some(Expr::Def(d(5))));
        assert_eq!(passed_in(with_default(), vec![func(1)]), func(1));
        assert_eq!(passed_in(with_default(), vec![undefined()]), Value::data());
        assert_eq!(passed_in(with_default(), vec![]), Value::data());
        // `as_data_typed`: `undefined` is data
        assert_eq!(as_data_typed(&world, &undefined()), Value::data());
    }

    #[test]
    fn a_default_fills_what_was_not_passed() {
        let rows = |assigned| vec![row(false, Some(Expr::Def(d(5))), assigned)];
        let value = |assigned: bool, key: Value| {
            let env = env(rows(assigned), vec![key]);
            let world = world(&env);
            eval(&world, &env, &Expr::Param(0))
        };
        assert_eq!(value(false, undefined()), func(5));
        // passed: the default is joined all the same (D72)
        assert_eq!(
            value(false, func(1)),
            Value::of([One::Fn(d(1)), One::Fn(d(5))], false)
        );
        // the open key
        let open = env(rows(false), vec![]);
        assert_eq!(
            eval(&world(&open), &open, &Expr::Param(0)),
            Value::of([One::Fn(d(5))], true)
        );
        assert_eq!(
            value(false, Value::of([One::Fn(d(1)), One::Undefined], false)),
            Value::of([One::Fn(d(1)), One::Fn(d(5))], false)
        );
        // `null` was passed: data brings no call, so the default is what is left
        assert_eq!(value(false, Value::data()), func(5));
        assert_eq!(value(true, undefined()), Value::of([One::Fn(d(5))], true));
    }

    #[test]
    fn a_default_sees_only_the_parameters_before_it() {
        let value = |rows: Vec<Param>, key: Vec<Value>, index: u32| {
            let env = env(rows, key);
            let world = world(&env);
            eval(&world, &env, &Expr::Param(index))
        };
        assert_eq!(
            value(
                vec![
                    row(false, None, false),
                    row(false, Some(Expr::Param(0)), false)
                ],
                vec![func(1), undefined()],
                1
            ),
            func(1)
        );
        // `a = a` names itself: unknown, and it returns
        assert_eq!(
            value(
                vec![row(false, Some(Expr::Param(0)), false)],
                vec![undefined()],
                0
            ),
            Value::unknown()
        );
        // a later parameter is not bound yet
        assert_eq!(
            value(
                vec![
                    row(false, Some(Expr::Param(1)), false),
                    row(false, None, false)
                ],
                vec![undefined()],
                0
            ),
            Value::unknown()
        );
    }

    /// `expr` in an env whose parameter 0 holds `slot`: what it is, and how many cuts were counted.
    fn counted(expr: Expr, slot: Value) -> (Value, u32) {
        let env = env(vec![row(false, None, false)], vec![slot]);
        let world = world(&env);
        let value = eval(&world, &env, &expr);
        (value, world.widened.get())
    }

    fn defs(n: usize) -> Expr {
        Expr::OneOf((1..=n as u32).map(|i| Expr::Def(d(i))).collect())
    }

    #[test]
    fn nine_functions_pass_the_cap_and_count_once() {
        let (value, count) = counted(defs(MAX_SET + 1), Value::unknown());
        assert!(value.is_wide());
        assert_eq!(count, 1);
    }

    #[test]
    fn eight_functions_are_a_set_and_count_nothing() {
        let (value, count) = counted(defs(MAX_SET), Value::unknown());
        assert!(!value.is_wide());
        assert_eq!(count, 0);
    }

    #[test]
    fn a_slot_that_was_wide_is_not_cut_by_the_join() {
        let expr = Expr::OneOf([Expr::Param(0), Expr::Def(d(1))].into());
        let (value, count) = counted(expr, Value::wide());
        assert!(value.is_wide());
        assert_eq!(count, 0);
    }

    /// The id of the variable of `d(9)`'s body whose name starts at `at`.
    fn vid(at: u32) -> VarId {
        VarId { def: d(9), at }
    }

    fn var_row(at: u32, param: Option<u32>, capable: bool, assigned: Vec<Expr>, open: bool) -> Var {
        Var {
            at,
            param,
            capable,
            assigned: assigned.into(),
            open,
            uses: Default::default(),
        }
    }

    /// A capable local at `at`, closed, with these assignments.
    fn local(at: u32, assigned: Vec<Expr>) -> Var {
        var_row(at, None, true, assigned, false)
    }

    fn of_var(world: &ByHand, env: &Env, at: u32) -> Value {
        eval(world, env, &Expr::Var(vid(at)))
    }

    #[test]
    fn a_local_is_the_join_of_what_is_assigned_to_it() {
        let env = env_with_vars(
            vec![],
            vec![],
            vec![
                // `let h = a; h = b;`
                local(10, vec![Expr::Def(d(1)), Expr::Def(d(2))]),
                // a write the table does not read
                var_row(20, None, true, vec![Expr::Def(d(1))], true),
                // never assigned
                local(30, vec![]),
                // a type that holds only data: no function is known there but the ones it is assigned (`a_data_typed_row_holds_what_it_is_assigned`)
                var_row(40, None, false, vec![Expr::Data], true),
                // read through another
                local(50, vec![Expr::Var(vid(10))]),
            ],
        );
        let world = world(&env);
        assert_eq!(
            of_var(&world, &env, 10),
            Value::of([One::Fn(d(1)), One::Fn(d(2))], false)
        );
        assert_eq!(
            of_var(&world, &env, 20),
            Value::of([One::Fn(d(1))], true),
            "open adds unknown"
        );
        assert_eq!(of_var(&world, &env, 30), Value::data());
        assert_eq!(of_var(&world, &env, 40), Value::data());
        assert_eq!(
            of_var(&world, &env, 50),
            Value::of([One::Fn(d(1)), One::Fn(d(2))], false)
        );
        // a name that is not a row of the table
        assert_eq!(of_var(&world, &env, 99), Value::unknown());
        // nothing was counted
        assert!(world.notes.borrow().is_empty());
        assert_eq!(world.widened.get(), 0);
    }

    /// D69, step 4e-b: a row that is not capable holds the functions it is assigned, closed, and is data when it is assigned none.
    #[test]
    fn a_data_typed_row_holds_what_it_is_assigned() {
        let at = |assigned: Vec<Expr>| {
            let env = env_with_vars(
                vec![],
                vec![],
                vec![var_row(10, None, false, assigned, false)],
            );
            of_var(&world(&env), &env, 10)
        };
        let closed = |ids: &[u32]| Value::of(ids.iter().map(|id| One::Fn(d(*id))), false);
        assert_eq!(at(vec![Expr::Def(d(1))]), closed(&[1]));
        assert_eq!(at(vec![Expr::Unknown]), Value::data());
        assert_eq!(at(vec![Expr::Data]), Value::data());
        assert_eq!(at(vec![Expr::Def(d(1)), Expr::Unknown]), closed(&[1]));
        // a parameter's row: what the key holds for it, and what it is assigned
        let env = env_with_vars(
            vec![Param {
                capable: false,
                ..row(false, None, true)
            }],
            vec![func(2)],
            vec![var_row(5, Some(0), false, vec![Expr::Def(d(1))], false)],
        );
        assert_eq!(of_var(&world(&env), &env, 5), closed(&[1, 2]));
    }

    /// `cb = cb || f`, the parameter being `d(9)`'s first.
    fn written_parameter() -> Env {
        env_with_vars(
            vec![row(false, None, true)],
            vec![func(1)],
            vec![var_row(
                5,
                Some(0),
                true,
                vec![Expr::OneOf([Expr::Param(0), Expr::Def(d(2))].into())],
                false,
            )],
        )
    }

    #[test]
    fn a_parameter_the_body_writes_is_what_was_passed_and_what_is_assigned() {
        let env = written_parameter();
        let by_hand = world(&env);
        assert_eq!(
            eval(&by_hand, &env, &Expr::Param(0)),
            Value::of([One::Fn(d(1)), One::Fn(d(2))], false),
            "closed: nothing unknown can be there"
        );
        // the open key passes nothing known
        let mut open = written_parameter();
        open.key = KeyData::default();
        let world_open = world(&open);
        assert_eq!(
            eval(&world_open, &open, &Expr::Param(0)),
            Value::of([One::Fn(d(2))], true)
        );
        // read through its name too
        assert_eq!(
            of_var(&world_open, &open, 5),
            Value::of([One::Fn(d(2))], true)
        );
    }

    #[test]
    fn two_variables_read_each_other_and_settle_whichever_is_read_first() {
        let rows = || {
            env_with_vars(
                vec![],
                vec![],
                vec![
                    // `g = a; g = h`, `h = g; h = b`
                    local(10, vec![Expr::Def(d(1)), Expr::Var(vid(20))]),
                    local(20, vec![Expr::Var(vid(10)), Expr::Def(d(2))]),
                ],
            )
        };
        let both = Value::of([One::Fn(d(1)), One::Fn(d(2))], false);
        let first = rows();
        let world_first = world(&first);
        assert_eq!(of_var(&world_first, &first, 20), both);
        assert_eq!(of_var(&world_first, &first, 10), both);
        let second = rows();
        let world_second = world(&second);
        assert_eq!(of_var(&world_second, &second, 10), both);
        assert_eq!(of_var(&world_second, &second, 20), both);
        assert!(world_second.notes.borrow().is_empty());
    }

    #[test]
    fn a_ring_that_needs_more_rounds_than_the_cap_opens_every_row() {
        // row k reads row k + 1, and the last also holds `a` and reads row 0 (a cycle): a value moves one row a round, so row 0 needs 40
        let ring = |length: u32| -> Vec<Var> {
            (0..length)
                .map(|k| {
                    let assigned = if k + 1 == length {
                        vec![Expr::Def(d(1)), Expr::Var(vid(0))]
                    } else {
                        vec![Expr::Var(vid((k + 1) * 10))]
                    };
                    local(k * 10, assigned)
                })
                .collect()
        };
        let env = env_with_vars(vec![], vec![], ring(40));
        let long = world(&env);
        for k in 0..40 {
            assert!(of_var(&long, &env, k * 10).is_open(), "row {k}");
        }
        // however many rows were read, the body was capped once
        assert_eq!(
            *long.notes.borrow(),
            BTreeMap::from([(VARIABLE_ROUNDS_CAPPED, 1)])
        );
        // a ring the cap holds is read exactly
        let env = env_with_vars(vec![], vec![], ring(20));
        let world = world(&env);
        assert_eq!(of_var(&world, &env, 0), func(1));
        assert!(world.notes.borrow().is_empty());
    }

    #[test]
    fn a_chain_is_read_exactly_however_long() {
        // row k reads row k + 1, and the last is `a`: no row is in a cycle, so each is evaluated once, from the row it reads (the old loop moved a value one row a
        // round and opened the body at 33 rows)
        let rows: Vec<Var> = (0..40)
            .map(|k| {
                let assigned = if k == 39 {
                    Expr::Def(d(1))
                } else {
                    Expr::Var(vid((k + 1) * 10))
                };
                local(k * 10, vec![assigned])
            })
            .collect();
        let env = env_with_vars(vec![], vec![], rows);
        let world = world(&env);
        for k in 0..40 {
            assert_eq!(of_var(&world, &env, k * 10), func(1), "row {k}");
        }
        assert!(world.notes.borrow().is_empty());
    }

    #[test]
    fn a_cut_set_in_a_variable_is_counted_once_however_many_rounds_it_took() {
        let env = env_with_vars(
            vec![],
            vec![],
            vec![
                local(10, vec![defs(MAX_SET + 1)]),
                // reads the first, so the body needs a second round to settle
                local(20, vec![Expr::Var(vid(10))]),
            ],
        );
        let world = world(&env);
        assert!(of_var(&world, &env, 10).is_wide());
        assert!(of_var(&world, &env, 20).is_wide());
        assert_eq!(world.widened.get(), 1);
        assert!(world.notes.borrow().is_empty());
    }

    #[test]
    fn with_locals_off_a_variable_is_unknown_and_a_written_parameter_is_tc2s() {
        let env = written_parameter();
        let world = world_knowing(&env, Caps::PARAMS);
        assert_eq!(of_var(&world, &env, 5), Value::unknown());
        assert_eq!(
            eval(&world, &env, &Expr::Param(0)),
            Value::of([One::Fn(d(1))], true),
            "what was passed, joined with unknown"
        );
    }

    #[test]
    fn a_variable_of_another_def_is_unknown() {
        let env = env_with_vars(vec![], vec![], vec![local(10, vec![Expr::Def(d(1))])]);
        let world = world(&env);
        let elsewhere = VarId { def: d(8), at: 10 };
        assert_eq!(eval(&world, &env, &Expr::Var(elsewhere)), Value::unknown());
        assert_eq!(of_var(&world, &env, 10), func(1));
    }

    /// A variable of the file's own code (`DefId::index` is `None`), asked of a function (`d(9)`): `module_value`'s answer when the layer knows `MODULES`.
    #[test]
    fn a_variable_of_a_files_code_read_from_a_function_is_the_worlds_answer() {
        let env = env(vec![], vec![]);
        let top = VarId {
            def: DefId::new(0, 0, None),
            at: 10,
        };
        let mut world = world_knowing(&env, Caps::BUILT);
        world
            .modules
            .insert(top, Value::of([One::Fn(d(1)), One::Fn(d(2))], false));
        assert_eq!(
            eval(&world, &env, &Expr::Var(top)),
            Value::of([One::Fn(d(1)), One::Fn(d(2))], false)
        );
        assert!(world.notes.borrow().is_empty());
        // a variable the world has no value for is unknown
        let other = VarId { at: 11, ..top };
        assert_eq!(eval(&world, &env, &Expr::Var(other)), Value::unknown());
    }

    /// Read from a file's own code the same variable of another file is unknown and counted once (one module's value does not read another's).
    #[test]
    fn a_variable_of_another_file_read_from_a_files_code_is_unknown_and_noted() {
        let function = env(vec![], vec![]);
        let file = DefId::new(0, 0, None);
        let env = Env::new(
            Arc::clone(&function.flow),
            DefId::new(0, 1, None),
            KeyData::default(),
        );
        let top = VarId { def: file, at: 10 };
        let mut world = world_knowing(&env, Caps::BUILT);
        world.modules.insert(top, func(1));
        assert_eq!(eval(&world, &env, &Expr::Var(top)), Value::unknown());
        assert_eq!(
            *world.notes.borrow(),
            BTreeMap::from([("module_reads_module", 1)])
        );
    }

    /// With `MODULES` off the layer is step 3's: unknown, and nothing is noted, from a function and from a file's code.
    #[test]
    fn with_modules_off_a_variable_of_a_file_is_unknown_and_nothing_is_noted() {
        let function = env(vec![], vec![]);
        let file = DefId::new(0, 0, None);
        let top = VarId { def: file, at: 10 };
        let step_3 = Caps::PARAMS | Caps::LOCALS | Caps::CAPTURES;
        let from_file = Env::new(
            Arc::clone(&function.flow),
            DefId::new(0, 1, None),
            KeyData::default(),
        );
        for env in [&function, &from_file] {
            let mut world = world_knowing(env, step_3);
            world.modules.insert(top, func(1));
            assert_eq!(eval(&world, env, &Expr::Var(top)), Value::unknown());
            assert!(world.notes.borrow().is_empty());
        }
    }

    /// A table of `d(index)`, nested in `around`, that hands over each of `reads` (so `needs` finds them), and declares these rows.
    fn nested(around: Option<DefId>, vars: Vec<Var>, reads: Vec<Expr>) -> Arc<Flow> {
        Arc::new(Flow {
            params: Box::new([]),
            sites: Box::new([]),
            anons: Box::new([]),
            handed: reads
                .into_iter()
                .map(|value| crate::flow::HandedFlow {
                    at: None,
                    value,
                    written: false,
                })
                .collect(),
            unhandled: 0,
            vars: vars.into(),
            unmodelled: 0,
            around,
            this_uses: None,
            arrow: false,
            returns: crate::flow::Returns::Unknown,
        })
    }

    /// `env`'s world, with these tables more and the layer knowing every built bit.
    fn world_with(env: &Env, tables: Vec<(DefId, Arc<Flow>)>, caps: Caps) -> ByHand {
        let mut world = world_knowing(env, caps);
        world.flows.extend(tables);
        world
    }

    /// The variable of `d(8)` at `at`: a def around `d(9)`.
    fn outer(at: u32) -> VarId {
        VarId { def: d(8), at }
    }

    fn all_caps() -> Caps {
        Caps::PARAMS | Caps::LOCALS | Caps::CAPTURES
    }

    /// The list a closure holds, through the world.
    fn list_of(world: &ByHand, value: &Value) -> (DefId, Vec<(VarId, Value)>) {
        match value.known() {
            [One::Closure(def, captures)] => (*def, world.captured(*captures).into_vec()),
            other => panic!("not one closure: {other:?}"),
        }
    }

    #[test]
    fn a_nested_def_is_a_closure_of_what_it_needs_here() {
        // `d(9)` declares `v` (at 10, holds `a`) and names `g` = `d(5)`, which reads `v` and `w`, a variable of `d(8)` that `d(9)` was given in its key
        let mut env = env_with_vars(vec![], vec![], vec![local(10, vec![Expr::Def(d(1))])]);
        env.key = KeyData {
            params: Box::new([]),
            this: Value::unknown(),
            captured: vec![(outer(77), func(3))].into(),
        };
        let tables = vec![
            (d(8), nested(None, vec![local(77, vec![])], vec![])),
            (
                d(5),
                nested(
                    Some(d(9)),
                    vec![],
                    vec![Expr::Var(vid(10)), Expr::Var(outer(77))],
                ),
            ),
        ];
        let on = world_with(&env, tables.clone(), all_caps());
        let value = eval(&on, &env, &Expr::Def(d(5)));
        let (def, list) = list_of(&on, &value);
        assert_eq!(def, d(5));
        assert_eq!(list, [(outer(77), func(3)), (vid(10), func(1))]);
        // a def that is not nested, or captures nothing, is the function
        assert_eq!(eval(&on, &env, &Expr::Def(d(1))), func(1));
        // with `CAPTURES` off the layer is step 2: the function, nothing captured
        let off = world_with(&env, tables, Caps::PARAMS | Caps::LOCALS);
        assert_eq!(eval(&off, &env, &Expr::Def(d(5))), func(5));
        assert!(on.notes.borrow().is_empty());
    }

    #[test]
    fn a_variable_of_a_def_around_is_what_the_key_captured() {
        let mut env = env_with_vars(vec![], vec![], vec![]);
        env.key = KeyData {
            params: Box::new([]),
            this: Value::unknown(),
            // sorted by `VarId`, as a key's list is
            captured: vec![
                // the file's own code is never captured, even if a key says so
                (
                    VarId {
                        def: DefId::new(0, 0, None),
                        at: 5,
                    },
                    func(4),
                ),
                (outer(77), func(3)),
            ]
            .into(),
        };
        let on = world_with(&env, vec![], all_caps());
        let of = |world: &ByHand, id: VarId| eval(world, &env, &Expr::Var(id));
        assert_eq!(of(&on, outer(77)), func(3));
        assert_eq!(of(&on, outer(78)), Value::unknown(), "the key has none");
        assert_eq!(
            of(
                &on,
                VarId {
                    def: DefId::new(0, 0, None),
                    at: 5
                }
            ),
            Value::unknown()
        );
        let off = world_with(&env, vec![], Caps::PARAMS | Caps::LOCALS);
        assert_eq!(of(&off, outer(77)), Value::unknown());
    }

    #[test]
    fn a_def_that_captures_a_variable_that_holds_itself_settles_without_the_cap() {
        // `let next = () => {}; function tick() { later(next) } next = tick;`: `next` holds an arrow and `tick`, which captures `next`
        let env = env_with_vars(
            vec![],
            vec![],
            vec![local(10, vec![Expr::Anon(0), Expr::Def(d(5))])],
        );
        let tables = vec![(d(5), nested(Some(d(9)), vec![], vec![Expr::Var(vid(10))]))];
        let world = world_with(&env, tables, all_caps());
        let value = of_var(&world, &env, 10);
        let notes = world.notes.borrow().clone();
        assert!(
            !notes.contains_key(VARIABLE_ROUNDS_CAPPED),
            "it settled: {notes:?}"
        );
        // every closure of `tick` it holds, and the arrow
        assert!(value.known().contains(&One::Anon(d(9), 0)));
        assert!(
            value
                .known()
                .iter()
                .any(|one| matches!(one, One::Closure(def, _) if *def == d(5)))
        );
        assert!(!value.is_open());
        // the cuts are said once each, by the last round alone: the rounds before it are quiet
        assert_eq!(notes, BTreeMap::from([(VALUE_WIDENED_DEPTH, 2)]));
        // read again, it is the same value and says nothing more
        assert_eq!(of_var(&world, &env, 10), value);
        assert_eq!(*world.notes.borrow(), notes);
    }

    #[test]
    fn a_closure_of_a_hundred_needs_holds_only_the_two_that_have_a_value() {
        // `g` = d(5), nested in `d(9)`, reads a hundred variables: `v` of `d(9)` (a row that holds `a`) and 99 of `d(8)`'s, of which the key holds one. `d(9)` has
        // more rows that `g` does not read: they are not in the closure, whatever they hold
        let mut env = env_with_vars(
            vec![],
            vec![],
            vec![
                local(10, vec![Expr::Def(d(1))]),
                local(20, vec![Expr::Def(d(2))]),
                local(30, vec![]),
            ],
        );
        env.key = KeyData {
            params: Box::new([]),
            this: Value::unknown(),
            captured: vec![(outer(500), func(3))].into(),
        };
        let rows: Vec<Var> = (0..99).map(|k| local(500 + k, vec![])).collect();
        let mut reads: Vec<Expr> = (0..99).map(|k| Expr::Var(outer(500 + k))).collect();
        reads.push(Expr::Var(vid(10)));
        let tables = vec![
            (d(8), nested(None, rows, vec![])),
            (d(5), nested(Some(d(9)), vec![], reads)),
        ];
        let world = world_with(&env, tables, all_caps());
        assert_eq!(world.needs(d(5)).len(), 100);
        let value = eval(&world, &env, &Expr::Def(d(5)));
        let (def, list) = list_of(&world, &value);
        assert_eq!(def, d(5));
        assert_eq!(list, [(outer(500), func(3)), (vid(10), func(1))]);
    }

    // ---- TC4 step 2: objects, behind `Caps::OBJECTS` --------------------------------------------------------------------------------------------------

    fn objects_on() -> Caps {
        Caps::PARAMS | Caps::LOCALS | Caps::OBJECTS
    }

    /// An env with no parameter, and a world that knows `PARAMS`, `LOCALS` and `OBJECTS`.
    fn with_objects() -> (Env, ByHand) {
        let env = env(vec![], vec![]);
        let world = world_knowing(&env, objects_on());
        (env, world)
    }

    fn def(index: u32) -> Expr {
        Expr::Def(d(index))
    }

    fn named(name: &str, value: Expr) -> Part {
        Part::Named(name.into(), value)
    }

    fn object_expr(parts: Vec<Part>) -> Expr {
        Expr::Object(parts.into())
    }

    fn member_expr(object: Expr, name: &str) -> Expr {
        Expr::Member(Box::new(object), name.into())
    }

    /// The members and completeness of the one object `value` is.
    fn members_of(world: &ByHand, value: &Value) -> (Vec<(String, Value)>, bool) {
        match value.known() {
            [One::Object(id)] if !value.is_open() => {
                let data = world.object_data(*id);
                let members = data
                    .members
                    .iter()
                    .map(|(name, value)| (name.to_string(), value.clone()))
                    .collect();
                (members, data.complete)
            }
            other => panic!("not one closed object: {other:?}"),
        }
    }

    fn opened(value: Value) -> Value {
        value.join(&Value::unknown())
    }

    #[test]
    fn objects_are_off_without_their_bit() {
        let env = env(vec![], vec![]);
        let world = world_knowing(&env, Caps::BUILT - Caps::OBJECTS - Caps::INSTANCES);
        let of = |expr: Expr| eval(&world, &env, &expr);
        let literal = || object_expr(vec![named("a", def(1))]);
        assert_eq!(of(literal()), Value::unknown());
        assert_eq!(of(member_expr(literal(), "a")), Value::unknown());
        assert_eq!(
            of(Expr::Omit(Box::new(literal()), ["a".into()].into())),
            Value::unknown()
        );
        assert_eq!(
            of(Expr::Default(Box::new(Expr::Undefined), Box::new(def(1)))),
            Value::unknown()
        );
        assert!(world.notes.borrow().is_empty());
    }

    #[test]
    fn an_object_literal_and_its_members() {
        let (env, world) = with_objects();
        let of = |expr: Expr| eval(&world, &env, &expr);
        let literal = || object_expr(vec![named("a", def(1))]);
        let value = of(literal());
        assert_eq!(
            members_of(&world, &value),
            (vec![("a".to_owned(), func(1))], true)
        );
        assert_eq!(of(member_expr(literal(), "a")), func(1));
        assert_eq!(of(member_expr(literal(), "b")), undefined());
        // the same literal twice is the same object
        assert_eq!(of(literal()), value);
        // a later member of a name replaces an earlier one
        let twice = of(object_expr(vec![named("a", def(1)), named("a", def(2))]));
        assert_eq!(members_of(&world, &twice).0, [("a".to_owned(), func(2))]);
    }

    #[test]
    fn a_spread_before_and_after() {
        let (env, world) = with_objects();
        let of = |expr: Expr| eval(&world, &env, &expr);
        let s = || object_expr(vec![named("a", def(1)), named("b", def(3))]);
        // the spread then `a`: `a` is `g`, `b` is `h`
        let after = of(object_expr(vec![Part::Spread(s()), named("a", def(2))]));
        assert_eq!(
            members_of(&world, &after),
            (
                vec![("a".to_owned(), func(2)), ("b".to_owned(), func(3))],
                true
            )
        );
        // `a`, then the spread: the spread replaces it
        let before = of(object_expr(vec![named("a", def(2)), Part::Spread(s())]));
        assert_eq!(
            members_of(&world, &before),
            (
                vec![("a".to_owned(), func(1)), ("b".to_owned(), func(3))],
                true
            )
        );
        // a spread with only `b` leaves `a` as written
        let only_b = || object_expr(vec![named("b", def(3))]);
        let kept = of(object_expr(vec![
            named("a", def(1)),
            Part::Spread(only_b()),
        ]));
        assert_eq!(
            members_of(&world, &kept),
            (
                vec![("a".to_owned(), func(1)), ("b".to_owned(), func(3))],
                true
            )
        );
        // a spread of nothing adds nothing
        let nothing = of(object_expr(vec![
            named("a", def(1)),
            Part::Spread(Expr::Undefined),
        ]));
        assert_eq!(
            members_of(&world, &nothing),
            (vec![("a".to_owned(), func(1))], true)
        );
        // a spread of something unknown: not complete, `a` may be replaced
        let unknown = object_expr(vec![named("a", def(1)), Part::Spread(Expr::Unknown)]);
        let value = of(unknown.clone());
        let (members, complete) = match value.known() {
            [One::Object(id)] => {
                let data = world.object_data(*id);
                (data.members.to_vec(), data.complete)
            }
            other => panic!("not one object: {other:?}"),
        };
        assert!(!complete);
        assert_eq!(members, [("a".into(), opened(func(1)))]);
        assert_eq!(of(member_expr(unknown, "b")), Value::unknown());
    }

    #[test]
    fn a_spread_that_is_not_one_complete_object_opens_what_came_before() {
        let (env, world) = with_objects();
        let of = |expr: Expr| eval(&world, &env, &expr);
        let data_and_function = |spread: Expr| {
            let value = of(object_expr(vec![named("a", def(1)), Part::Spread(spread)]));
            match value.known() {
                [One::Object(id)] => world.object_data(*id),
                other => panic!("not one object: {other:?}"),
            }
        };
        for spread in [
            Expr::Data,
            def(2),
            Expr::OneOf([object_expr(vec![]), object_expr(vec![named("b", def(2))])].into()),
            Expr::OneOf([Expr::Undefined, Expr::Unknown].into()),
        ] {
            let data = data_and_function(spread.clone());
            assert!(!data.complete, "{spread:?}");
            assert_eq!(
                data.members.to_vec(),
                [("a".into(), opened(func(1)))],
                "{spread:?}"
            );
        }
        // one object that is itself not complete: its members are copied, and what came before is open
        let incomplete = object_expr(vec![named("b", def(2)), Part::Unnamed]);
        let data = data_and_function(incomplete);
        assert!(!data.complete);
        assert_eq!(
            data.members.to_vec(),
            [("a".into(), opened(func(1))), ("b".into(), opened(func(2)))]
        );
    }

    #[test]
    fn an_unnamed_part_opens_what_came_before() {
        let (env, world) = with_objects();
        let value = eval(
            &world,
            &env,
            &object_expr(vec![named("a", def(1)), Part::Unnamed, named("b", def(2))]),
        );
        let data = match value.known() {
            [One::Object(id)] => world.object_data(*id),
            other => panic!("not one object: {other:?}"),
        };
        assert!(!data.complete);
        assert_eq!(
            data.members.to_vec(),
            [("a".into(), opened(func(1))), ("b".into(), func(2))]
        );
    }

    #[test]
    fn a_variable_that_holds_an_object_settles() {
        // `x = f; x = g;  y = { a: x }`: y reads x, and no row is in a cycle, so each is evaluated once
        let env = env_with_vars(
            vec![],
            vec![],
            vec![
                local(10, vec![def(1), def(2)]),
                local(20, vec![object_expr(vec![named("a", Expr::Var(vid(10)))])]),
            ],
        );
        let world = world_knowing(&env, objects_on());
        let a_of_y = eval(&world, &env, &member_expr(Expr::Var(vid(20)), "a"));
        assert_eq!(a_of_y, Value::of([One::Fn(d(1)), One::Fn(d(2))], false));
        // one object literal is evaluated once a row and round: one row, one round
        assert_eq!(world.made.get(), 1);
        let y = of_var(&world, &env, 20);
        assert!(!y.is_open());
        assert_eq!(y.known().len(), 1);
    }

    #[test]
    fn a_cycle_through_a_member_settles_closed() {
        // `x = f; x = y.a;  y = { a: x }`: x and y read each other, so they iterate, from "nothing yet" (rule 6 inside one body, TC6 step 5c). Round one reads
        // `a` of nothing yet, which is nothing yet and not unknown, so nothing sticks: x is `{f}` and closed. Before 5c the rows started at data, `a` of data was
        // unknown, and the round join kept it (`{f}` and open)
        let env = env_with_vars(
            vec![],
            vec![],
            vec![
                local(10, vec![def(1), member_expr(Expr::Var(vid(20)), "a")]),
                local(20, vec![object_expr(vec![named("a", Expr::Var(vid(10)))])]),
            ],
        );
        let world = world_knowing(&env, objects_on());
        let x = of_var(&world, &env, 10);
        assert_eq!(x, func(1));
        assert!(world.notes.borrow().is_empty());
    }

    #[test]
    fn rows_are_solved_in_the_order_of_their_reads() {
        // `opts` (a parameter whose key holds `{ onDone: save }`), `o = opts`, `onDone = o.onDone`, the rows written in the order onDone, o, opts: the worst order
        // for a loop over the rows in index order, which reads `onDone` through a row that has not been computed
        let vars = vec![
            local(10, vec![member_expr(Expr::Var(vid(20)), "onDone")]),
            local(20, vec![Expr::Var(vid(30))]),
            var_row(30, Some(0), true, vec![], false),
        ];
        // the object is interned before the key that holds it is made; the world's table of this def is not read
        let world = world_knowing(&param_env(Value::unknown()), objects_on());
        let object = world.object(vec![("onDone".into(), func(5))], true).0;
        let held = Value::of([One::Object(object.expect("an object"))], false);
        let env = env_with_vars(vec![row(false, None, false)], vec![held], vars);
        let on_done = of_var(&world, &env, 10);
        assert_eq!(on_done, func(5));
        assert!(!on_done.is_open());
        assert!(world.notes.borrow().is_empty());
    }

    #[test]
    fn a_new_reads_its_callee_for_the_order_whether_or_not_the_world_knows_instances() {
        // `const a = new b; const b = f`: the only reading of `b` is the callee of a `new`; the order is made with every form entered
        let env = env_with_vars(
            vec![],
            vec![],
            vec![
                local(10, vec![Expr::New(Box::new(Expr::Var(vid(20))))]),
                local(20, vec![def(1)]),
            ],
        );
        for caps in [Caps::BUILT, Caps::BUILT - Caps::INSTANCES] {
            let world = world_knowing(&env, caps);
            assert_eq!(reads_of_row(&world, &env, 0), [1], "{caps:?}");
        }
    }

    #[test]
    fn a_cycle_among_rows_still_gives_both_their_functions() {
        // `a = b; b = a | f`
        let env = env_with_vars(
            vec![],
            vec![],
            vec![
                local(10, vec![Expr::Var(vid(20))]),
                local(20, vec![Expr::OneOf([Expr::Var(vid(10)), def(1)].into())]),
            ],
        );
        let world = world(&env);
        assert_eq!(of_var(&world, &env, 10), func(1));
        assert_eq!(of_var(&world, &env, 20), func(1));
    }

    #[test]
    fn the_components_come_after_what_they_read() {
        // 0 reads 1, 1 reads 2 and 3, 2 and 3 read each other, 4 reads itself and 0
        let reads = vec![vec![1], vec![2, 3], vec![3], vec![2], vec![0, 4]];
        assert_eq!(
            components(&reads),
            vec![vec![2, 3], vec![1], vec![0], vec![4]]
        );
        // a deep chain does not overflow the stack
        let chain: Vec<Vec<usize>> = (0..100_000)
            .map(|k| if k + 1 < 100_000 { vec![k + 1] } else { vec![] })
            .collect();
        let found = components(&chain);
        assert_eq!(found.len(), 100_000);
        assert_eq!(found[0], vec![99_999]);
    }

    #[test]
    fn omit_and_default() {
        let (env, world) = with_objects();
        let of = |expr: Expr| eval(&world, &env, &expr);
        let ab = || object_expr(vec![named("a", def(1)), named("b", def(3))]);
        let rest = of(Expr::Omit(Box::new(ab()), ["a".into()].into()));
        assert_eq!(
            members_of(&world, &rest),
            (vec![("b".to_owned(), func(3))], true)
        );
        // an object that was not complete stays so
        let incomplete = of(Expr::Omit(
            Box::new(object_expr(vec![named("a", def(1)), Part::Unnamed])),
            ["a".into()].into(),
        ));
        match incomplete.known() {
            [One::Object(id)] => assert!(!world.object_data(*id).complete),
            other => panic!("not one object: {other:?}"),
        }
        // anything but one closed object is unknown
        assert_eq!(
            of(Expr::Omit(Box::new(def(1)), ["a".into()].into())),
            Value::unknown()
        );
        assert_eq!(
            of(Expr::Omit(Box::new(Expr::Unknown), ["a".into()].into())),
            Value::unknown()
        );
        let default = |value: Expr| of(Expr::Default(Box::new(value), Box::new(def(2))));
        // nothing there: the default
        assert_eq!(
            default(member_expr(object_expr(vec![]), "a")),
            func(2),
            "a missing member of a complete object is undefined"
        );
        // something there: it, and the default beside it (D72)
        assert_eq!(
            default(member_expr(object_expr(vec![named("a", def(1))]), "a")),
            Value::of([One::Fn(d(1)), One::Fn(d(2))], false)
        );
        // nothing known: the default, and open
        assert_eq!(default(Expr::Unknown), opened(func(2)));
        // `null` is data: it brings no call, so the default is what is left
        assert_eq!(default(Expr::Data), func(2));
    }

    /// A parameter's default and a pattern element's default are one rule (`defaulted`): the same answers for the same value.
    #[test]
    fn a_parameters_default_and_an_elements_default_are_one_rule() {
        for key in [
            undefined(),
            func(1),
            Value::unknown(),
            Value::data(),
            Value::of([One::Fn(d(1)), One::Undefined], false),
        ] {
            let env = env(vec![row(false, Some(def(5)), false)], vec![key.clone()]);
            let world = world_knowing(&env, objects_on());
            let as_parameter = eval(&world, &env, &Expr::Param(0));
            let as_element = defaulted(&world, key.clone(), || func(5));
            assert_eq!(as_parameter, as_element, "{key:?}");
        }
    }

    #[test]
    fn a_member_of_other_values() {
        // the parameter has a row of variables: a parameter with none is not trusted, and an object read through it is open
        let base = env_with_vars(
            vec![row(false, None, false)],
            vec![],
            vec![var_row(5, Some(0), true, vec![], false)],
        );
        let world = world_knowing(&base, objects_on());
        let object = |members: Vec<(&str, Value)>| {
            let members = members.into_iter().map(|(n, v)| (n.into(), v)).collect();
            world.object(members, true).0.unwrap()
        };
        let (o1, o2) = (object(vec![("a", func(1))]), object(vec![("a", func(2))]));
        // `a` of a value held in the parameter slot of the key
        let of = |held: Value| {
            let env = Env::new(
                Arc::clone(&base.flow),
                base.def,
                KeyData {
                    params: vec![held].into(),
                    this: Value::unknown(),
                    captured: Box::new([]),
                },
            );
            eval(&world, &env, &member_expr(Expr::Param(0), "a"))
        };
        // a function, and data, have members we do not know
        assert_eq!(of(func(9)), Value::unknown());
        assert_eq!(of(Value::data()), Value::unknown());
        // nothing: reading through it gives nothing
        assert_eq!(of(undefined()), undefined());
        // two objects: the join
        assert_eq!(
            of(Value::of([One::Object(o1), One::Object(o2)], false)),
            Value::of([One::Fn(d(1)), One::Fn(d(2))], false)
        );
        // an object that may be something else too
        assert_eq!(of(Value::of([One::Object(o1)], true)), opened(func(1)));
        // an object and nothing: the member, or `undefined`
        assert_eq!(
            of(Value::of([One::Object(o1), One::Undefined], false)),
            Value::of([One::Fn(d(1)), One::Undefined], false)
        );
        // an unknown value
        assert_eq!(of(Value::unknown()), Value::unknown());
    }

    #[test]
    fn objects_nest_two_deep() {
        let (env, world) = with_objects();
        let of = |expr: Expr| eval(&world, &env, &expr);
        let counted = || world.notes.borrow().clone();
        // `{x: {y: f}}` keeps `y`
        let two = object_expr(vec![named("x", object_expr(vec![named("y", def(1))]))]);
        assert_eq!(of(member_expr(member_expr(two.clone(), "x"), "y")), func(1));
        assert!(counted().is_empty());
        // `{x: {y: {z: f}}}` is one level too deep: `x`, the object of depth 2, is removed from its member, which is open, and the cut is counted once
        let three = object_expr(vec![named(
            "x",
            object_expr(vec![named("y", object_expr(vec![named("z", def(1))]))]),
        )]);
        assert_eq!(of(member_expr(three.clone(), "x")), Value::unknown());
        assert_eq!(counted(), BTreeMap::from([(VALUE_WIDENED_DEPTH, 1)]));
    }

    #[test]
    fn one_depth_for_lists_and_objects_in_both_directions() {
        let (_, world) = with_objects();
        let (inner, _) = world.object(vec![("y".into(), func(1))], true);
        let (middle, _) = world.object(
            vec![("x".into(), Value::of([One::Object(inner.unwrap())], false))],
            true,
        );
        let middle = Value::of([One::Object(middle.unwrap())], false);
        // a captured value that is an object of depth 2 makes a list of depth 3: removed, counted once
        let var = |at: u32| VarId { def: d(8), at };
        assert_eq!(world.capture(vec![(var(1), middle.clone())]), (None, 1));
        let (made, cut) = world.capture(vec![(var(1), middle), (var(2), func(2))]);
        assert_eq!(cut, 1);
        assert_eq!(world.captured(made.unwrap()).to_vec(), [(var(2), func(2))]);
        // a closure whose list is depth 2 as a member makes an object of depth 3: written as its function, counted once
        let (one, _) = world.capture(vec![(var(1), func(1))]);
        let (two, _) = world.capture(vec![(
            var(1),
            Value::of([One::Closure(d(2), one.unwrap())], false),
        )]);
        let held = Value::of([One::Closure(d(3), two.unwrap())], false);
        let (made, cut) = world.object(vec![("k".into(), held)], true);
        assert_eq!(cut, 1);
        assert_eq!(world.object_data(made.unwrap()).members[0].1, func(3));
    }

    #[test]
    fn too_many_members_is_unknown() {
        let literal =
            |n: usize| object_expr((0..n).map(|i| named(&format!("k{i}"), def(1))).collect());
        let (env, world) = with_objects();
        let value = eval(&world, &env, &literal(64));
        assert!(matches!(value.known(), [One::Object(_)]));
        assert!(world.notes.borrow().is_empty());
        let value = eval(&world, &env, &literal(65));
        assert_eq!(value, Value::unknown());
        assert_eq!(
            *world.notes.borrow(),
            BTreeMap::from([(VALUE_WIDENED_MEMBERS, 1)])
        );
    }

    // ---- TC4 step 3b: an object that cannot be trusted is read open ---------------------------------------------------------------------------------

    /// An env with one named, capable parameter whose row of variables is at 5 (`vid(5)`), the key holding `held` for it.
    fn param_env(held: Value) -> Env {
        env_with_vars(
            vec![row(false, None, false)],
            vec![held],
            vec![var_row(5, Some(0), true, vec![], false)],
        )
    }

    /// A world for `param_env`, and the object `{a: f1}` interned in it.
    fn world_and_object(caps: Caps) -> (ByHand, ObjectId) {
        let world = world_knowing(&param_env(Value::unknown()), caps);
        let (made, _) = world.object(vec![("a".into(), func(1))], true);
        (world, made.unwrap())
    }

    #[test]
    fn an_untrusted_parameter_gives_its_objects_opened() {
        let (world, o) = world_and_object(objects_on());
        world.untrusted.borrow_mut().insert(vid(5));
        let env = param_env(Value::of([One::Object(o)], false));
        let read = eval(&world, &env, &Expr::Param(0));
        assert_eq!(
            members_of(&world, &read),
            (vec![("a".to_owned(), opened(func(1)))], false)
        );
        assert_eq!(
            eval(&world, &env, &member_expr(Expr::Param(0), "a")),
            opened(func(1))
        );
        // a member that is not there reads unknown: the object is not complete
        assert_eq!(
            eval(&world, &env, &member_expr(Expr::Param(0), "b")),
            Value::unknown()
        );
        // the slot holds the function and the object: the function stays, the value stays closed, the object is opened
        let both = param_env(Value::of([One::Fn(d(1)), One::Object(o)], false));
        let read = eval(&world, &both, &Expr::Param(0));
        assert!(!read.is_open());
        assert!(read.contains(One::Fn(d(1))));
        let objects: Vec<ObjectId> = read
            .known()
            .iter()
            .filter_map(|one| match one {
                One::Object(id) => Some(*id),
                _ => None,
            })
            .collect();
        assert_eq!(objects.len(), 1);
        assert_ne!(objects[0], o);
        let data = world.object_data(objects[0]);
        assert!(!data.complete);
        assert_eq!(data.members.to_vec(), [("a".into(), opened(func(1)))]);
    }

    #[test]
    fn a_trusted_parameter_gives_its_object_as_it_is() {
        let (world, o) = world_and_object(objects_on());
        let env = param_env(Value::of([One::Object(o)], false));
        assert_eq!(
            eval(&world, &env, &member_expr(Expr::Param(0), "a")),
            func(1)
        );
        assert!(world.trust_asked.get() > 0);
    }

    #[test]
    fn a_value_with_no_object_is_not_asked_and_not_changed() {
        let (world, _) = world_and_object(objects_on());
        world.untrusted.borrow_mut().insert(vid(5));
        let env = param_env(func(1));
        assert_eq!(eval(&world, &env, &Expr::Param(0)), func(1));
        assert_eq!(world.trust_asked.get(), 0);
    }

    #[test]
    fn a_pattern_parameter_is_never_opened() {
        let (world, o) = world_and_object(objects_on());
        // every variable of the test is untrusted
        for at in 0..10 {
            world.untrusted.borrow_mut().insert(vid(at));
        }
        let env = env(
            vec![Param {
                named: false,
                ..row(false, None, false)
            }],
            vec![Value::of([One::Object(o)], false)],
        );
        assert_eq!(
            eval(&world, &env, &member_expr(Expr::Param(0), "a")),
            func(1)
        );
        assert_eq!(world.trust_asked.get(), 0);
    }

    #[test]
    fn with_objects_off_nothing_is_opened_or_asked() {
        let (world, o) = world_and_object(Caps::PARAMS | Caps::LOCALS);
        world.untrusted.borrow_mut().insert(vid(5));
        let held = Value::of([One::Object(o)], false);
        let env = param_env(held.clone());
        assert_eq!(eval(&world, &env, &Expr::Param(0)), held);
        assert_eq!(world.trust_asked.get(), 0);
    }

    #[test]
    fn a_second_name_reads_the_object_its_first_name_gave() {
        let (world, o) = world_and_object(objects_on());
        // `x` is parameter 0 (row 5); `o = x` (row 6); `x` is untrusted, `o` is not
        world.untrusted.borrow_mut().insert(vid(5));
        let env = env_with_vars(
            vec![row(false, None, false)],
            vec![Value::of([One::Object(o)], false)],
            vec![
                var_row(5, Some(0), true, vec![], false),
                local(6, vec![Expr::Param(0)]),
            ],
        );
        assert_eq!(
            eval(&world, &env, &member_expr(Expr::Var(vid(6)), "a")),
            opened(func(1))
        );
    }

    #[test]
    fn a_captured_variable_is_opened_by_its_declaring_defs_trust() {
        let (world, o) =
            world_and_object(Caps::PARAMS | Caps::LOCALS | Caps::CAPTURES | Caps::OBJECTS);
        let env = Env::new(
            Arc::new(Flow {
                params: Box::new([]),
                sites: Box::new([]),
                anons: Box::new([]),
                handed: Box::new([]),
                unhandled: 0,
                vars: Box::new([]),
                unmodelled: 0,
                around: Some(d(8)),
                this_uses: None,
                arrow: false,
                returns: crate::flow::Returns::Unknown,
            }),
            d(9),
            KeyData {
                params: Box::new([]),
                this: Value::unknown(),
                captured: Box::new([(outer(5), Value::of([One::Object(o)], false))]),
            },
        );
        let read = || eval(&world, &env, &member_expr(Expr::Var(outer(5)), "a"));
        assert_eq!(read(), func(1));
        world.untrusted.borrow_mut().insert(outer(5));
        assert_eq!(read(), opened(func(1)));
    }

    #[test]
    fn a_module_variable_is_opened_when_not_trusted() {
        let (mut world, o) =
            world_and_object(Caps::PARAMS | Caps::LOCALS | Caps::MODULES | Caps::OBJECTS);
        let top = VarId {
            def: DefId::new(0, 0, None),
            at: 3,
        };
        world
            .modules
            .insert(top, Value::of([One::Object(o)], false));
        let env = env(vec![], vec![]);
        let read = || eval(&world, &env, &member_expr(Expr::Var(top), "a"));
        assert_eq!(read(), func(1));
        world.untrusted.borrow_mut().insert(top);
        assert_eq!(read(), opened(func(1)));
    }

    /// `value` as a key holds it.
    fn reduced(world: &ByHand, value: Value) -> Value {
        for_key(world, &value)
    }

    #[test]
    fn an_object_in_a_key_keeps_what_can_reach_a_call() {
        let (_, world) = with_objects();
        let make = |members: Vec<(&str, Value)>, complete: bool| {
            let members = members
                .into_iter()
                .map(|(name, value)| (name.into(), value))
                .collect();
            made_object(&world, members, complete)
        };
        let data = Value::data;
        let fun = || func(1);
        let nothing_known = |value: Value| members_of(&world, &value);
        let unknown = Value::unknown;

        // { a: data } -> unknown: an object that keeps nothing and is not complete is not kept (D72)
        assert_eq!(reduced(&world, make(vec![("a", data())], true)), unknown());
        // {} complete -> the same object
        let empty = make(vec![], true);
        assert_eq!(reduced(&world, empty.clone()), empty);
        assert_eq!(nothing_known(reduced(&world, empty)), (vec![], true));
        // { f: Fn } -> itself, complete
        let with_fn = make(vec![("f", fun())], true);
        assert_eq!(reduced(&world, with_fn.clone()), with_fn);
        assert_eq!(
            nothing_known(reduced(&world, with_fn)),
            (vec![("f".to_owned(), fun())], true)
        );
        // { f: Fn, a: data } -> { f: Fn } not complete
        assert_eq!(
            nothing_known(reduced(
                &world,
                make(vec![("f", fun()), ("a", data())], true)
            )),
            (vec![("f".to_owned(), fun())], false)
        );
        // { u: Undefined } -> unknown: `undefined` brings no call
        assert_eq!(
            reduced(&world, make(vec![("u", undefined())], true)),
            unknown()
        );
        // { u: Undefined | Fn } -> { u: Fn }: `undefined` is dropped from a member
        let undefined_or_fn = Value::of([One::Fn(d(1)), One::Undefined], false);
        assert_eq!(
            nothing_known(reduced(&world, make(vec![("u", undefined_or_fn)], true))),
            (vec![("u".to_owned(), fun())], true)
        );
        // { o: open } -> unknown: a bare unknown member is dropped
        assert_eq!(
            reduced(&world, make(vec![("o", unknown())], true)),
            unknown()
        );
        // { o: open ∪ Fn } -> itself (complete, `o` still open)
        let open_or_fn = fun().join(&unknown());
        let with_open_or_fn = make(vec![("o", open_or_fn.clone())], true);
        assert_eq!(reduced(&world, with_open_or_fn.clone()), with_open_or_fn);
        assert_eq!(
            nothing_known(reduced(&world, with_open_or_fn)),
            (vec![("o".to_owned(), open_or_fn)], true)
        );
        // { o: open ∪ { b: data } } -> unknown: the member is reduced before it is asked whether it reaches a call
        let open_or_data = make(vec![("b", data())], true).join(&unknown());
        assert_eq!(
            reduced(&world, make(vec![("o", open_or_data)], true)),
            unknown()
        );
        // { inner: { u: Undefined } } -> unknown
        let inner_undefined = make(vec![("inner", make(vec![("u", undefined())], true))], true);
        assert_eq!(reduced(&world, inner_undefined), unknown());
        // { f: Fn, o: open } -> { f: Fn } not complete
        assert_eq!(
            nothing_known(reduced(
                &world,
                make(vec![("f", fun()), ("o", unknown())], true)
            )),
            (vec![("f".to_owned(), fun())], false)
        );
        // { inner: { a: data } } -> unknown
        let inner_data = make(vec![("inner", make(vec![("a", data())], true))], true);
        assert_eq!(reduced(&world, inner_data), unknown());
        // { inner: { f: Fn } } -> itself
        let inner_fn = make(vec![("inner", make(vec![("f", fun())], true))], true);
        assert_eq!(reduced(&world, inner_fn.clone()), inner_fn);
        // { inner: { f: Fn, a: data } } -> { inner: { f: Fn } not complete }: the object inside is reduced too
        let inner_mixed = make(
            vec![("inner", make(vec![("f", fun()), ("a", data())], true))],
            true,
        );
        let (members, complete) = nothing_known(reduced(&world, inner_mixed));
        assert!(complete);
        assert_eq!(members.len(), 1);
        assert_eq!(
            nothing_known(members[0].1.clone()),
            (vec![("f".to_owned(), fun())], false)
        );
        // a value that holds { a: data } and { b: data } is unknown: both objects keep nothing
        let two = make(vec![("a", data())], true).join(&make(vec![("b", data())], true));
        assert_eq!(two.known().len(), 2);
        assert_eq!(reduced(&world, two), unknown());
        // `undefined` is dropped from a value; what brings a call stays
        assert_eq!(
            reduced(&world, Value::of([One::Fn(d(1)), One::Undefined], false)),
            fun()
        );
        // a value that holds no function, class or object is unknown: undefined, data, a bare unknown and a wide value are one key
        for value in [undefined(), data(), unknown(), Value::wide()] {
            assert_eq!(reduced(&world, value.clone()), unknown(), "{value:?}");
        }
        // a function beside an open slot stays both
        let open_fn = fun().join(&unknown());
        assert_eq!(reduced(&world, open_fn.clone()), open_fn);
        // an open value that holds { a: data } is unknown; with a function it keeps the function, open
        let open_with = make(vec![("a", data())], true).join(&unknown());
        assert_eq!(reduced(&world, open_with.clone()), unknown());
        assert_eq!(reduced(&world, open_with.join(&fun())), open_fn);
    }

    #[test]
    fn opening_twice_is_the_same_object() {
        let (world, o) = world_and_object(objects_on());
        let once = objects_opened(&world, Value::of([One::Fn(d(2)), One::Object(o)], false));
        assert_eq!(objects_opened(&world, once.clone()), once);
    }

    // ---- TC4 step 4d: a method that is called can change its own object ------------------------------------------------------------------------------------

    /// The table of a def that is called as a method: what it does with `this` (`None` for a class member), whether it is an arrow, and its anonymous functions
    /// (`true` for an arrow).
    fn method(this_uses: Option<Uses>, arrow: bool, anons: &[bool]) -> Arc<Flow> {
        Arc::new(Flow {
            this_uses,
            arrow,
            ..Arc::try_unwrap(with_anons(anons)).expect("made here, held once")
        })
    }

    /// A method that writes through `this`.
    fn writer() -> Arc<Flow> {
        method(
            Some(Uses {
                escapes: true,
                ..Uses::default()
            }),
            false,
            &[],
        )
    }

    /// A method that does nothing with `this`.
    fn reader() -> Arc<Flow> {
        method(Some(Uses::default()), false, &[])
    }

    fn calling(names: &[&str]) -> Calls {
        Calls {
            any: false,
            names: names.iter().map(|&name| name.into()).collect(),
        }
    }

    /// An object value with these members.
    fn object_of(world: &ByHand, members: Vec<(&str, Value)>, complete: bool) -> Value {
        let (made, _) = world.object(
            members
                .into_iter()
                .map(|(name, value)| (name.into(), value))
                .collect(),
            complete,
        );
        Value::of([One::Object(made.expect("few members"))], false)
    }

    #[test]
    fn a_called_method_that_may_write_opens_the_object() {
        // d(1) writes through `this`, d(2) only reads it, d(3) is an arrow with no `this`, d(4) has no table, d(5) is a class member (no `this_uses`),
        // d(6) calls `clear` on `this`, d(7) writes, d(8) calls a method by a name that is not read; d(10) has an anonymous arrow, d(11) an anonymous
        // function expression
        let env = env(vec![], vec![]);
        let world = world_with(
            &env,
            vec![
                (d(1), writer()),
                (d(2), reader()),
                (d(3), method(None, true, &[])),
                (d(5), method(None, false, &[])),
                (
                    d(6),
                    method(
                        Some(Uses {
                            called: Box::new(["clear".into()]),
                            ..Uses::default()
                        }),
                        false,
                        &[],
                    ),
                ),
                (d(7), writer()),
                (
                    d(8),
                    method(
                        Some(Uses {
                            called_any: true,
                            ..Uses::default()
                        }),
                        false,
                        &[],
                    ),
                ),
                (d(10), with_anons(&[true])),
                (d(11), with_anons(&[false])),
                (d(11), with_anons(&[false])),
            ],
            objects_on(),
        );
        // `true` is "opened": the member `f` of a complete object is called
        let opens = |member: Value| {
            let object = object_of(&world, vec![("f", member)], true);
            changed_by_methods(&world, &object, &calling(&["f"]))
        };
        // a def whose `this_uses` escapes
        assert!(opens(func(1)));
        // a def whose `this_uses` is trusted and empty
        assert!(!opens(func(2)));
        // an arrow def
        assert!(!opens(func(3)));
        // a def with no table
        assert!(opens(func(4)));
        // a def with `this_uses: None` that is not an arrow (a class member, a constructor)
        assert!(opens(func(5)));
        // a member that is open
        assert!(opens(Value::of([One::Fn(d(2))], true)));
        assert!(opens(Value::unknown()));
        // a closure of a writer, as a def (its list is interned in the world)
        let (captures, _) = world.capture(vec![(vid(1), func(2))]);
        let closure = One::Closure(d(1), captures.expect("one captured variable"));
        assert!(opens(Value::of([closure], false)));
        // one writer among several known members
        assert!(opens(Value::of([One::Fn(d(2)), One::Fn(d(1))], false)));

        // `m` is missing from a complete object: nothing; from one that is not complete: the call may be to a method that is not seen
        let complete = object_of(&world, vec![("f", func(1))], true);
        assert!(!changed_by_methods(&world, &complete, &calling(&["m"])));
        let partial = object_of(&world, vec![("f", func(2))], false);
        assert!(changed_by_methods(&world, &partial, &calling(&["m"])));
        // and a name that is there is read as it is, though the object is not complete
        assert!(!changed_by_methods(&world, &partial, &calling(&["f"])));

        // a writer that is a member but is not called
        let two = object_of(&world, vec![("f", func(2)), ("w", func(1))], true);
        assert!(!changed_by_methods(&world, &two, &calling(&["f"])));
        assert!(changed_by_methods(&world, &two, &calling(&["f", "w"])));

        // a called name one level down: `{ inner: { f: writer } }` with `f` called
        let inner = object_of(&world, vec![("f", func(1))], true);
        let outer = object_of(&world, vec![("inner", inner)], true);
        assert!(changed_by_methods(&world, &outer, &calling(&["f"])));
        assert!(!changed_by_methods(&world, &outer, &calling(&["g"])));
        // a member that is data, or an object that has nothing called in it, cannot write
        let data = object_of(&world, vec![("inner", Value::data())], true);
        assert!(!changed_by_methods(&world, &data, &calling(&["inner"])));

        // `reset` is trusted and calls `clear` on `this`; `clear` writes: the name `clear` is called too
        let chain = object_of(&world, vec![("reset", func(6)), ("clear", func(7))], true);
        assert!(changed_by_methods(&world, &chain, &calling(&["reset"])));
        // and when `clear` only reads, nothing writes
        let calm = object_of(&world, vec![("reset", func(6)), ("clear", func(2))], true);
        assert!(!changed_by_methods(&world, &calm, &calling(&["reset"])));
        // `reset` calls `clear` and the object has none: a complete object leaves it, one that is not complete does not
        let lone = object_of(&world, vec![("reset", func(6))], true);
        assert!(!changed_by_methods(&world, &lone, &calling(&["reset"])));
        let lone_open = object_of(&world, vec![("reset", func(6))], false);
        assert!(changed_by_methods(&world, &lone_open, &calling(&["reset"])));

        // a call by a name that is not read: every member is called, and an object that is not complete is yes at once
        let any = Calls {
            any: true,
            names: Box::new([]),
        };
        assert!(changed_by_methods(&world, &partial, &any));
        assert!(changed_by_methods(&world, &complete, &any));
        let calm_members = object_of(&world, vec![("a", func(2)), ("b", func(3))], true);
        assert!(!changed_by_methods(&world, &calm_members, &any));
        // a method that calls another by a name that is not read: every member of the object is then called
        let by_any = object_of(&world, vec![("reset", func(8)), ("w", func(1))], true);
        assert!(changed_by_methods(&world, &by_any, &calling(&["reset"])));
        let by_any_calm = object_of(&world, vec![("reset", func(8)), ("r", func(2))], true);
        assert!(!changed_by_methods(
            &world,
            &by_any_calm,
            &calling(&["reset"])
        ));
        let by_any_open = object_of(&world, vec![("reset", func(8))], false);
        assert!(changed_by_methods(
            &world,
            &by_any_open,
            &calling(&["reset"])
        ));

        // anonymous functions
        assert!(opens(Value::of([One::AnonFunction], false)));
        assert!(!opens(Value::of([One::AnonArrow], false)));
        assert!(!opens(Value::of([One::Undefined], false)));
        // an `Anon` is not in an interned object (the normal form writes it `AnonArrow`), so these members are in objects made by hand: a non-arrow, an arrow,
        // one with no table, one past the last anonymous function of its def
        let opens_raw = |member: One| {
            let id = ObjectId::new(1000);
            world.raw.borrow_mut().insert(
                id,
                ObjectData {
                    members: Box::new([("f".into(), Value::of([member], false))]),
                    complete: true,
                },
            );
            changed_by_methods(
                &world,
                &Value::of([One::Object(id)], false),
                &calling(&["f"]),
            )
        };
        assert!(opens_raw(One::Anon(d(11), 0)));
        assert!(!opens_raw(One::Anon(d(10), 0)));
        assert!(opens_raw(One::Anon(d(4), 0)));
        assert!(opens_raw(One::Anon(d(10), 1)));
    }

    #[test]
    fn a_trusted_variable_is_opened_only_by_a_method_that_may_write() {
        let env = env(vec![], vec![]);
        let world = world_with(&env, vec![(d(1), writer()), (d(2), reader())], objects_on());
        let at = vid(5);
        let held = |member: Value| object_of(&world, vec![("f", member), ("g", func(2))], true);
        // trusted with no calls: as it is, and no note
        let written = held(func(1));
        assert_eq!(as_read(&world, Some(at), written.clone()), written);
        assert!(!world.notes.borrow().contains_key(OBJECT_OPENED_BY_METHOD));
        // trusted, `g` called (it reads): as it is
        world.called.borrow_mut().insert(at, calling(&["g"]));
        assert_eq!(as_read(&world, Some(at), written.clone()), written);
        assert!(!world.notes.borrow().contains_key(OBJECT_OPENED_BY_METHOD));
        // trusted, `f` called (it writes): opened, and counted once
        world.called.borrow_mut().insert(at, calling(&["f"]));
        let read = as_read(&world, Some(at), written.clone());
        assert_eq!(read, objects_opened(&world, written.clone()));
        assert_ne!(read, written);
        assert_eq!(world.notes.borrow()[OBJECT_OPENED_BY_METHOD], 1);
        // a value with no object is left alone, and the world is not asked
        let asked = world.trust_asked.get();
        assert_eq!(as_read(&world, Some(at), func(1)), func(1));
        assert_eq!(world.trust_asked.get(), asked);
        // not trusted: opened, and not counted as this rule
        world.untrusted.borrow_mut().insert(at);
        assert_eq!(
            as_read(&world, Some(at), written.clone()),
            objects_opened(&world, written.clone())
        );
        assert_eq!(world.notes.borrow()[OBJECT_OPENED_BY_METHOD], 1);
        // no variable: opened
        assert_eq!(
            as_read(&world, None, written.clone()),
            objects_opened(&world, written)
        );
    }
}
