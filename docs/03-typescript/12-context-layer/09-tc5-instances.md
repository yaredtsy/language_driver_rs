# 03.12.09 TC5: instances

```
TC5
├── 1. what the user sees
├── 2. `sem`: constructions, the static class, a member of a class
├── 3. values: `Instance`, and its two sources
├── 4. dispatch: the one place an engine's answer is replaced
├── 5. `this`
├── 6. the shared scenario
├── 7. fixtures and tests
└── 8. steps
```

Depends on TC2 (TC3 for locals; TC4 only for the mixed rows). No core change. This is the phase people mean by "context-sensitive":
a call through an interface shows the class that was passed.

## 1. What the user sees

Patterns C1–C6 of [02](02-patterns.md); line f of the tour; the scenario `two-callers`.

| Code | Before | TC5 |
|---|---|---|
| `function emit(w: Writer) { w.write(); }` (an interface) · `emit(new JsonWriter())` | unresolved (D43) | `emit` → `JsonWriter.write` |
| the same with `Writer` a class and `write` overridden | `emit` → `Writer.write` | `emit` → `JsonWriter.write` |
| `emit(this.json)`, the field declared `JsonWriter` | unresolved | `emit` → `JsonWriter.write` |
| `class Job { run() { this.step(); } }` · `new Upload().run()` | `Job.run` → `Job.step`, or unresolved if `step` is abstract | `Job.run` → `Upload.step` |
| `const w: Writer = new JsonWriter(); w.write();` | unresolved: the checker answers the declared type | `JsonWriter.write` |
| `function emit(w) { w.write(); }` in a `.js` file · `emit(new JsonWriter())` | `Unresolved(any_or_untyped)` | `emit` → `JsonWriter.write` |
| `emit(flag ? new JsonWriter() : new CsvWriter())` | unresolved | both, two nodes at one site |

## 2. `sem`

| New | What | From tsrs |
|---|---|---|
| `Expr::New(site)` | the value of a `new` expression: an instance of the class the site's **engine answer** constructs. A `new` whose class is a value (TC4's `Class`) gives an instance of that class | the site's own resolution |
| `Expr::This` | `this`, in a method, a constructor, an accessor, an object literal's method, and in the anonymous functions and arrow defs inside them | the syntax; `ast::get_this_container` |
| the **static class** of an expression | for each argument and each receiver of the table: the project class its static type is an instance of, if it is one class | `get_type_at_location`, `ObjectFlags::Class`, `Type::symbol` → the class's def |
| `Sem::member(class, name)`, asked through the `World` trait ([03](03-design.md) §15.4), so `eval` still needs no engine | what `name` is on an instance of `class`: a def with a body (the class's own, or the nearest base class's), a signature without a body, external, or nothing | `get_property_of_type_exported` on the class's instance type; the declaration → the def, as a callee is resolved today |

## 3. Values

`One::Instance(class)`: an object of this class. No fields (TC8), no identity. (Corrected at §9 row 1: there is no `exact` flag. The
paragraph below is kept for the two sources; its last sentences about the flag are superseded.)

It has two sources, and they are not equally strong:

| Source | The claim | Rests on |
|---|---|---|
| `new C(…)` followed to here | it **is** a `C` | the value the layer followed |
| the static class of an expression the layer has **no** value for | the checker says it is a `C`; a subclass may be behind it | the type. The same strength as today's row `class-instance`, which already answers `w.write()` with `C`'s method when `w: C` |

The second is D27's idea from Python ("where the walk holds nothing, the engine's exact type"), used for an argument instead of a
callee. It is what lets `emit(this.json)` resolve inside `emit` before fields exist. Both give a complete value, **and the value
says which it is**: `exact: true` for the first row, `false` for the second. They are different values and different keys from the first
day, because adding the flag later would move every digest that holds an instance. Python keeps the same two apart
(`OriginKey::is_built_here`, the only ground for a `Basis::Path` edge).

On the edge: core's `Basis` is already per edge (`Path`, `Type`, `Name`, `Likely`). What cannot say it is the flat solver's `Target`, which
stamps the language's one `BASIS` on every edge. Letting a `Target` carry its basis is a small core change with a note of its own, the same
one Rust's plan lists for RC3 ([`04-rust/02-architecture.md`](../../04-rust/02-architecture.md) §9, row 3). Until it lands, every edge of
the layer has `Basis::Type`, which is true of the weaker source and not false of the stronger. When it lands, an edge that rests on an
exact instance is `Basis::Path`.

An interface, a type literal, a union of classes, `any`: no static class. (A union could give a set; not before a count asks.)

## 4. Dispatch

At a site whose callee is `Member(r, m)`:

```
v = eval(r)                                  or {Instance(static class of r)} when v has no known member
for each known member of v:
    Instance(C)   sem.member(C, m):   a def with a body     → Call(def, key with this = {Instance(C)})
                                      external               → External
                                      a signature, nothing   → the engine's answer for this site
    Object        TC4's member read
+ the engine's answer, if v is open
```

**This is the one place the layer replaces an answer the engine gave** ([03](03-design.md) §7): the engine says `Writer.write` because
`w` is declared `Writer`; the value says the object is a `JsonWriter`, whose class has its own `write`. The engine's edge is dropped
only when `v` is complete. "Never fewer edges" is checked accordingly: such a site must still have a target, and the target must be
the same method or an override of it in a subclass of the engine's class (a test asserts that relation for every replaced edge).

Never replaced: `super.m()`, a static method called on the class by name, a function called by name.

## 5. `this`

> **From TC3 (step 8b's measure on vscode, 2026-11-26):** a constructor parameter property (`constructor(private _x: X)`) written as
> `this._x = …` or `this._x ??= …` is read today as an unmodelled write **of the parameter** (the property's name in `this._x` has the
> parameter's symbol), so the parameter's row is open (safe, less precise; 18 tables in vscode). Writing `this._x` does not change the
> parameter variable: when this phase reads `this.x`, such a write belongs to the field, and `written_identifiers` leaves the name of a
> property access out of a variable's writes.

`Key.this` is the receiver's value. `Expr::This` evaluates to it.

| Where | `Key.this` |
|---|---|
| a method called on a tracked receiver (`r.m()`) | `eval(r)`, or its static class |
| a constructor reached by `new C()` or `<C />` | `{Instance(C)}`: the class being **built**, also in a base class's constructor reached through `super(…)`. So `this.setup()` in the base constructor finds the subclass's `setup`, as JavaScript does |
| a method of an object literal, called on the literal | the `Object` value (TC4) |
| an arrow def inside a method (`const later = () => this.flush()`) | captured like a variable: `this` is a member of `needs` (TC3) |
| a function called with no receiver, a static method, an entry | unknown |

`this` is in the key only when relevant, by TC2 §8's rule: the body calls a method on `this`, passes it, returns it, or a nested def
reads it. A method that never mentions `this` has one context for every receiver.

## 6. The shared scenario

`scenarios/two-callers` is the program of row 2 of §1. `expected.precise.tree` is **empty today** (its README: "The file is Python's to
write"). TC5 writes the tree the rules give, by hand, before running:

```
main
  read_json
    JsonWriter
    emit
      JsonWriter.write
  read_csv
    CsvWriter
    emit
      CsvWriter.write
```

`[check]` against Python's own answer for its program; the file is shared, so the commit says which language wrote it. TypeScript then
lists `two-callers` as precise (TC2's per-scenario level).

## 7. Fixtures and tests

`instance-interface` · `instance-two-callers` · `instance-base-class` (overridden) · `instance-inherited` (not overridden: the base's
method) · `instance-static-class` · `instance-declared-wider` · `instance-either` · `instance-abstract` · `instance-signature-only`
(a `declare class`: the engine's answer) · `instance-external-base` (a method inherited from a library class: `External`) ·
`instance-this-dispatch` · `instance-this-in-constructor` · `instance-this-in-arrow-def` · `instance-this-not-relevant` (one context) ·
`instance-literal-this` · `instance-class-value` (`new C()` with `C` a parameter, then a method) · `instance-javascript` ·
`instance-entry` (asked at `emit`: today's tree).
Added by the review: `instance-exact-and-static` (`emit(new Json())` and `emit(this.json)`). **Corrected at §9 row 1: one key, one
context** (Python's `Fp::Opaque`). `instance-external-base`: the engine's answer stays, counted (§9 row 4).

| Test | |
|---|---|
| the three properties on every fixture | |
| every replaced edge is an override of the engine's target (§4) | rule 5, for the one case that removes an edge |
| the default policy rows `interface`, `class-instance`, `union` | unchanged |
| `scenarios/two-callers` at `Level::Precise` | the shared definition of done |
| the tour's line f | its final column |
| the four projects | the per-site measure; contexts per function (N6 again, with instances) |

## 8. Steps

As first planned; **superseded by §9's table** ("The steps, as they will be built").

| # | Do | Proof |
|---|---|---|
| 1 | `sem`: `New`, the static class, `Sem::member` | table snapshots; unit tests of `member` on the `extends` fixtures that exist |
| 2 | `Instance`; `eval`: `New`; the static-class fallback | `instance-interface`, `instance-static-class`, `instance-declared-wider` |
| 3 | dispatch at member-call sites; the replaced-edge test | `instance-base-class`, `instance-inherited`, `instance-external-base` |
| 4 | `Key.this`, `Expr::This`, the constructor's `this`, `this` in `needs` | `instance-this-*` |
| 5 | the precise tree of `two-callers` | the scenario passes |
| 6 | the four projects | `ENGINE.md` |
| 7 | (mine) `policy.md`, `ENGINE.md` | reviewed |
| 8 | the layer on by default (D64): `Options::new` gives `Precision::Precise`; what asks for the default options moves (the CLI without a precision, a driver's request), what names its precision does not (the context table's two halves, the scenarios' default trees); the tag notes say the default trees changed | the list of what moved, each read; then the first tag that carries the layer (the owner's) |

## 9. Checked against the code (reviewer, 2026-11-28, at `f7fb98d`, after TC4)

Read against `value.rs`, `eval.rs` (`member`, `for_key`, `reaches_a_call`), `key.rs` (`KeyData`, `bind`, `CanonKey`), `walk.rs`
(`resolve_from_env`, `members`, `keyed`, `construction`), `sem/flow.rs` (`site`, `expr_of`, `written_identifiers`, `this_uses`),
`relevance.rs`, `needs.rs`, `caps.rs`, and Python's `interp/key.rs`, `member.rs`, `value.rs`. The engine's answers below were probed
with `typescript-cli calls … --precise` built at HEAD, on a scratch file holding each row of §1.

**What holds.**

- `Caps::INSTANCES` (16) exists and nothing reads it.
- `One::Class` (TC4 step 7) is a value, and `walk::members` constructs it at a `new` and a JSX tag: an instance is one step from there.
- What the engine answers today: an interface method (`w.write()`, `w: Writer`) is `function_typed_value`, origin "a parameter" (D43);
  an abstract `this.step()` is `function_typed_value`, origin "this"; `const w: Writer = new JsonWriter(); w.write()` is
  `function_typed_value`; a class-typed receiver is the declared class's method (`w: Base` → `Base.write`), an inherited one the
  base's (`CsvWriter` → `Base.write`); a `declare class` method is a `Call` to its signature (a leaf); `emitI(this.json)` resolves
  nothing inside `emitI`.
- So **the open cases need no new path.** TC4 step 5's open-entry path (`resolve_from_env`, first branch) already evaluates a member
  callee and draws each function the value holds. Once `member()` of an `Instance(C)` is `C`'s method, the interface, the abstract
  method, the untyped `.js` parameter and `const w: Writer` all resolve through it. Only the **class-typed** receiver, where the engine
  named a def, needs a new rule: the replacement of §4.
- TC4 step 5 already writes a class-typed member callee as `OneOf([Def(the engine's method), Member(r, m)])` when `r` reads a name
  (`sem/flow.rs` `site`), which the add-beside path reads. A receiver that is not a name (`new Upload().run()`) is not kept there: row 3.
- `CanonKey` grows by fields that are skipped when empty (`captured`): a `this` skipped when unknown keeps every digest.

**What changes** (each decided here; none is the owner's):

| # | The plan said | The code (or Python) says | So |
|---|---|---|---|
| 1 | §3: `Instance { class, exact }`; the two sources are different values and keys "from the first day"; "Python keeps the same two apart (`OriginKey::is_built_here`)" | Python keeps them apart **only inside the walk that built the object**, for the edge's `Basis`. Its key writes both as `Fp::Opaque(class)` (`interp/key.rs`: "the digest would only differ"), and an object rebuilt from a key is `OriginKey::Entry`, never built here | **`One::Instance(DefId)`, no flag.** `emit(new Json())` and `emit(this.json)` give one key. "Built here" is a fact of the walk (a `New` in the same body), read when core's `Target` carries a basis; since the key never holds it, no digest moves then. Row `instance-exact-and-static` shows **one** context |
| 2 | §2: `Expr::New(site)`, the class the site's engine answer constructs | TC4 made a class a value: `expr_of` writes `Expr::Class` for a class name, and a `Class` held by a parameter is constructed | **`Expr::New(Box<Expr>)`**: the `new`'s callee expression. Each `Class(C)` of its value gives `Instance(C)`; anything else in it (a function, unknown, open) leaves the value open. One rule for `new JsonWriter()` and for `new C()` with `C` a parameter (`instance-class-value`). A library class is unknown |
| 3 | §2: the static class "for each argument and each receiver" | the table is read once per program and is plain data; `eval` has no engine (§15.4) | read **into the table**: `Arg::class: Option<DefId>`, and for a call whose callee is a property access, `SiteFlow::receiver: Option<Expr>` (the access's object, as `expr_of` writes it: `new Upload().run()` has no name there, so the `OneOf` of TC4 step 5 does not keep it) and `SiteFlow::receiver_class: Option<DefId>`; a class is asked only where the `Expr` is not already a value (not a def, an anonymous function, a class, data, `undefined`, an object, a `new`). `eval` does not read them; `key::bind` uses `Arg::class` where the argument's value has no known member (D69: a value before a type). **[measure]** the table's read time on the compiler, step 1 |
| 4 | §4: dispatch as one loop over `eval(r)` | two paths exist (the open entry, the add-beside of D59); a member's value does not keep its receiver | (a) `member()` of `Instance(C)` asks `World::member(C, m)`: a def with a body is `Fn(def)` (bare: what the method of a nested class captures is unknown, which is sound); a signature or nothing is unknown; a library method is unknown and counted `instance_member_external` (a value never holds a library function, so no `External` target comes from a value; the engine's open answer stays). (b) **the replacement**, the one new rule, where the engine named defs and no open entry: the site has a `receiver` `r` and its callee's name `m`, the layer knows `INSTANCES`, `eval(r)` is closed and not empty, and every member is an `Instance(C)` whose `World::member(C, m)` is a def that is one of the engine's defs or overrides one (`C` is that def's class or below it: `World::bases`). Then the targets are those defs alone, counted `instance_dispatch_replaced`. Otherwise today's rule. (c) `members()`: an `Instance` called as a function leaves the value open |
| 5 | §5: `Key.this` | `KeyData` has `params` and `captured` | `KeyData::this: Value`; `CanonKey::this` skipped when unknown, so every digest stays, and a pin with a `this` is added last. Set **per target**: a call at a site with a `receiver` `r` gets the members of `eval(r)` that lead to it (`Instance(C)` whose `member(C, m)` is the target, `Object` whose `m` holds it), open if `eval(r)` is; with no value, the receiver's static class; a construction gets `{Instance(C)}`; a `super(…)` the caller's own `this` (`FlowKind::Super`); anything else unknown |
| 6 | §5: "`this` is a member of `needs`" | `needs` and capture lists are lists of `VarId` | the `this` of def `d` is the variable `VarId { def: d, at: u32::MAX }` (`VarId::this_of`: no name starts there), written `CanonVar { name: "this", nth: 0 }` (no variable can be named `this`). TC3's needs, captures and relevance then carry it with no path of their own. `Expr::This(d)`: `d` is the nearest def around the `this` that has a `this` of its own (a function, a method, an accessor, a constructor, and a class property whose initializer is an arrow: its `this` is the instance). An anonymous `function () {}` has its own and is not a def: `Unknown` |
| 7 | §5: `this` relevant by TC2 §8's rule | `World::relevant` is one `bool` per parameter, empty for a def with none | it returns `Relevant { params, this }`; `this` is marked as a parameter is, from the atoms `Expr::This(own def)` |
| 8 | §5's note: a parameter property's write | `written_identifiers` takes every write-access `Identifier`, so `this._x = …`'s `_x` | as the note says, at step 4 |
| 9 | (not said) | `for_key`, `reaches_a_call`, `kept_by_data`, `member_order`, `canon` and the trust rule match `One` with no `_` arm | `Instance`: kept by data; reaches a call (it has methods); never opened by the trust rule (it has no members to write before TC8); `Canon::Instance(StableDef)` last; ordered with `Class` |
| 10 | the README's point 8 | no off file for `INSTANCES` | `instances-off.txt` blessed first, before any code reads the bit |
| 11 | §8 step 1 | the rule since TC4 (handoffs 15, 16): the design is probed by the coder, not by a reviewer's patch | each step's first commit blesses its rows with today's code; the second makes the change and stops if anything else moves |
| 12 | (not said) | a project class passed through generic code (vscode's `this._register(new Emitter())`) puts an `Instance` in a relevant slot, so each class splits a context although no method is called on it there | **[measure]** at step 2, on V-NOC, the private codebase and the compiler: contexts, and the top three functions by contexts. If a helper splits by class for nothing, the remedy (relevance by kind: a slot is relevant for an instance only when a member call reaches it) is decided then, not before |

**The steps, as they will be built:**

| # | Do | Proof |
|---|---|---|
| 1 | 1a: the rows of steps 2–4 blessed with today's code, and `instances-off.txt`. 1b: `sem`: `Sem::member`, `Sem::bases` (through `World`); the table: `Expr::New`, `Expr::This`, `Arg::class`, `SiteFlow::receiver`, `SiteFlow::receiver_class`, `FlowKind::Super`; `eval` gives `New` and `This` unknown | table snapshots (`tour.flow.txt`); unit tests of `member` and `bases` on the `extends` fixtures; no graph moves; the table's read time on the compiler |
| 2 | `One::Instance`; `eval` of `New`; `member()` of an instance; the static class in `bind`; `INSTANCES` in `Caps::BUILT` | `instance-interface`, `-static-class`, `-declared-wider`, `-javascript`, `-either`, `-class-value`, `-entry`, `-exact-and-static`, `-external-base`, `-signature-only`; row 12 measured |
| 3 | the replacement (row 4 b); the replaced-edge test (the allowance by site accepts a site only where each removed edge has an override among the new targets) | `instance-base-class`, `-inherited`, `-two-callers` |
| 4 | `this`: 4a `KeyData::this`, a method call's `this`, the receiver's static class, relevance, the pins; 4b a constructor's `this` (`new`, `super`), `this` captured by a nested def, an object literal's `this`, the parameter property's write | `instance-this-*`, `instance-literal-this` |
| 5 | the precise tree of `two-callers` | the scenario passes |
| 6 | the four projects | `engine/12-tc5.md` |
| 7 | (mine) `policy.md`, `ENGINE.md` | reviewed |
| 8 | the layer on by default (§8 row 8) | as §8 says |

**Step 2, as decided for the build (2026-11-29).** Instances get a value; `INSTANCES` joins `Caps::BUILT`.

- `One::Instance(DefId)`, last; `Canon::Instance(StableDef)`, last, with its pin. `kept_by_data`, `reaches_a_call`: true (an instance
  has methods); `member_order`: with `Class`; `changed_by_methods`, the trust rule: nothing (no members to write before TC8); nesting
  depth 0; `names_are_known`: its class.
- `eval`: `New(x)`, with the bit only: each `Class(C)` of `x`'s value is `Instance(C)`; the value is open if `x`'s is or holds anything
  else; a wide `x` is unknown. `This` stays unknown (step 4). `member()` of `Instance(C)`: `World::member(C, m)`; `Def(d)` is `Fn(d)`
  (bare), anything else unknown.
- The static class: `bind`'s reader takes the whole `Arg`; `walk::key_of` passes `eval::or_static_class(world, value, arg.class)`, which
  gives `{Instance(C)}` (closed) where the value is exactly unknown (no member, open, not wide) and the bit is on; anything else as it was.
- **One reading for the solve, needs and relevance.** `needs::Reads { objects, instances }` (`Reads::of(world)`) replaces the `objects:
  bool` of `each_in` / `each_expr` and of the needs and relevance memos (a memo shared by requests is keyed by every bit it reads,
  handoff 13): `New(x)` reads `x` when `instances`. The solve's row order (`eval::reads_of_row`) reads with `Reads::of(world)`; the trust
  rule and the member-cut measure keep today's reading (`objects: true, instances: false`), so they do not move.
- `walk::members`: an `Instance` called as a function leaves the value open.
- `instance_member_external` is counted in `walk`, not in `eval` (an `eval` note counts each evaluation, not each site): at the start of
  `resolve_from_env`'s open-entry branch, once per site, when the site has a `receiver`, its callee names `m` (a `Member`, alone or the one
  `Member` of a `OneOf`), and an `Instance(C)` of the receiver's value has `World::member(C, m) == External`.
- What moves: the step-2 rows as `policy.md` says (the three step-3 rows show the add-beside half), the tour (line f, `main`),
  `member-named-by-type-instance` (a digest; the same edges). The three remaining `Caps::BUILT - Caps::OBJECTS` are pinned with
  `- Caps::INSTANCES` first (`engine/12-tc5.md`).
- **Corrected at the build (the coder's stop).** Every row that passes an instance gets a key that holds it, so `instance-inherited`,
  `-signature-only` and `-external-base` move by a digest too (the same edges). And `scenarios/two-callers` changes with the layer on
  (the add-beside half: `Writer.write` beside each writer's own), which two tests held equal to the default: the CLI's
  `precise_prints_what_no_flag_prints` drops `two-callers` from its list (TC5 changes it on purpose), and
  `the_shared_scenarios_with_the_layer_on_give_their_trees` reads `two-callers` with `Precision::Default` **until step 3**, a stated
  stopgap: at step 2 its layer-on tree is neither the default nor the precise one. Step 3 removes the stopgap and names `two-callers` in
  `PreciseFor`, with `expected.precise.tree` written by hand first (§6; this moves §8's step 5 into step 3).

**Step 2-fix, as decided (2026-11-29).** Three guards the step's mutations found unguarded:

- `eval::reads_of_row` reads with `Reads::ALL` (`objects` and `instances` both true), not `Reads::of(world)`: before step 2 it read objects
  always, and a row's order in the solve is safest with every dependency (a superset only joins components). The step's brief changed
  it by mistake.
- Mutation (d) (`each_in` never enters `New`): unit tests on hand-made tables in `needs.rs`, `relevance.rs` and `eval.rs`, where `New(x)`
  is the only reading of `x`. **On a real program it cannot be seen**: every `new` is a site of its own, whose callee is read as a site's,
  so the readers already reach `x`. The same holds for mutation (e) (the memos keyed without `instances`): nothing on a real table
  differs between the two keys, so no test can see it; the key stays, as the rule for memos says.
- Mutation (f) (`instance_member_external` counted in `eval`): row `instance-external-member-read`, a member of an instance read into a
  variable and called once: said once.

**Step 2-fix as built** (`baa705d`): as decided, with two readings corrected by the coder: `relevance::Marks::atoms` has its own
`New` arm, so mutation (d) is caught by the needs and the order tests, the relevance test guards the arm; and the body's solve evaluates
through `Quiet` (its notes silenced), so a count in `eval`'s arm gives the site's number and no row can tell it from the count in `walk`.
A count inside `World::member` (every question) is caught (2 for 1). The row stays.

**Step 3, as decided for the build (2026-11-29).** The replacement, and `two-callers` precise.

- **The receiver carries its name.** At `new Upload().run()` the callee is the engine's `Def` alone, so the name called is not in the
  table. Step 1's two fields become one: `SiteFlow::receiver: Option<Receiver>`, `struct Receiver { expr: Expr, name: Box<str>, class:
  Option<DefId> }` (the access's name as `expr_of` reads it: a private name keeps its `#`, an element access its string key).
  `instance_member_external` reads `receiver.name`; `walk::callee_name` goes.
- **`walk::replaced`**, asked at the start of `resolve_from_env`'s first branch (the engine has no open entry), before the
  `LOCALS`/`holds_name` test, since a receiver need not be a name: with `INSTANCES`, every entry of `found` a `Resolved::Def(e)` that is
  not a class, a receiver `r`, and `eval(r)` closed, not empty, every member an `Instance(C)` for which `World::member(C, name)` is
  `Def(d)` with `d` one of the `e` or **overriding** one: `class_of(d)` and `class_of(e)` are `World::flow(·).around`, and `class_of(e)`
  is in `World::bases(class_of(d))`. Then the targets are the distinct `d`, by stable id, as calls (the key comes after, as for any call;
  no tripwire: the relation stands in for it). If the set of `d` equals the set of `e`, nothing is said (today's rule runs). Otherwise
  `instance_dispatch_replaced` once, and the site is listed. Any condition not met: today's rule, unchanged.
- **The allowance.** The walk lists each replaced site with the engine's defs and the new ones (`TypeScript::note_replaced`, as
  `note_emptied`). `typescript_analysis::testing` returns `Walked { emptied, replaced }` (both `#[non_exhaustive]`); `never_fewer_edges`
  allows a lost edge to a context of `e` at a site only where a replaced record of that site names `e` and the graph with the layer on has
  an edge there to each of its new defs; and for each record it checks that the engine's and the new defs are methods of the same name (the
  qname's last part) and that the graph off has the engine's edges there. The class relation is the code's own check, guarded by the
  mutation that drops it (`instance-not-subclass` would be replaced).
- `scenarios/two-callers/expected.precise.tree` is written (by the reviewer, by hand, §6's tree); the stopgap of step 2 goes and
  `two-callers` joins `PreciseFor`.

**Step 3, corrected at the build (2026-12-01, the coder's stop).** A method the layer replaces at every call is never reached with the
layer on, so its body's edges are absent, and `never_fewer_edges` reported them. The coder's rule (a replaced engine def with no context
in the graph on is "gone": its own edges and sites are not checked; the calls into it are, as replacements) is right in kind and one level
deep: what only that body calls is absent too (`Writer.write → base → deeper`). Decided: **gone is transitive**. A def is gone when the
graph on has no context of it and every edge into it in the graph off is either replaced away (the allowance (a)) or leaves a gone def;
the entry's def is never gone. Computed as a fixpoint from the replaced engine defs. Rows `instance-replaced-subtree` (the depth) and
`instance-open-receiver` (an open receiver is never replaced: the coder's mutation (b), not caught before); a hand-built case of
`never_fewer_edges` where a record names `X` and the lost edge is to `Y` at the same site (mutation (d)).

**Step 4, as decided for the build (2026-12-01).** In two prompts. **4a**, the `this` of a method called on a receiver:

- `KeyData::this: Value`, unknown by default, through every step a parameter slot goes through (the normal form, `for_key`);
  `CanonKey::this` is skipped when it is unknown, so every digest stays; a pin with a `this`, added last.
- Set per target in `walk::keyed`, for a `Target::Call(func, …)` at a site with a `receiver` (the replaced, the added and the engine's
  targets alike): `v = eval(receiver.expr)`; it keeps each `Instance(c)` with `World::member(c, name) == Def(func)` and each `Object` whose
  member `name` holds `func` (a `Fn` or a `Closure` of it), open if `v` is open. When `v` has no known member, the receiver's static
  class `c`, if `World::member(c, name) == Def(func)`: `{Instance(c)}`. Anything else: unknown. Only with `INSTANCES`.
- Relevance: `World::relevant` gives one more flag, the **last**, for `this` (a slice of `params.len() + 1`, also for a def with no
  parameter): marked from the atom `Expr::This(own)` when `Reads::instances`. A `this` that is not relevant is unknown in the key.
- `eval` of `Expr::This(d)` with `d` the body's own def: the key's `this`, with every object opened (`objects_opened`) when the def's
  `Flow::this_uses` is `Some` and says `escapes` (a body that writes through its `this` or lets it go); otherwise as it is. An instance has
  nothing to open. `This` of another def stays unknown until 4b.
- `this` is a name: `walk::holds_name` and `sem/flow.rs` `reads_a_name` take `Expr::This(_)` as one (step 5 of TC4 then writes `this.m()`'s
  engine-named callee with the read beside it); `reads_many_sources`: none.
- What moves: `instance-this-dispatch`, `-this-static-receiver`, `-this-arrow-property` (new), `-literal-this` (a digest),
  `method-this-calls-this` (`reset` → `main.<locals>.clear`), and table snapshots where a `this.m()` callee gains its read.

**4a, corrected at the build (2026-12-01, the coder's stop).** (1) `scenarios/method-on-class` changes with the layer on by a digest:
`counter.bump()` with `counter: Counter` gives `Counter.bump` the key `this = {Instance(Counter)}` (the static class), since `bump` reads
`this`. That is wanted: a method's own class as its `this` brings a call wherever the body passes `this` on (`emit(this)` with `emit`
taking an interface). The CLI's `precise_prints_what_no_flag_prints` drops `method-on-class`, as it dropped `two-callers`. (2)
`this_of_target` keeping no member of a known, closed value (the engine's method beside the layer's at a site the replacement refused, as
in `instance-not-subclass`) gives **unknown**, not a closed empty value (data): what runs that method's body there is not known.

**4b**, the rest of `this`:

- A construction's `this`: `walk::keyed` gives `Target::Construct`'s `init` key `this = {Instance(class)}` at a `New` or `Jsx` site
  (and through a class value, TC4 step 7); at a `Super` site (`super(…)`), the caller's own `this` (`eval(Expr::This(env.def))`).
  Relevance: a `Super` site marks the body's `this` (it passes it on).
- `this` captured by a nested def: `VarId::this_of(d) = VarId { def: d, at: u32::MAX }`, written `CanonVar { def, name: "this", nth: 0 }`
  by the key's printer. `needs::reads` takes `Expr::This(d)` with `d` not the body's own def as `this_of(d)` (with `Reads::instances`);
  `eval::function` passes `this_of(env.def)` with the key's `this` when the nested def needs it; `eval` of `Expr::This(d)` of another def
  reads the key's captured entry, objects opened (a nested def cannot know whether its outer def writes `this`). Relevance marks `this`
  when a nested def named in the table needs `this_of(def)`.
- The parameter property's write (§5's note): `written_identifiers` leaves out an `Identifier` that is the name of a property access.
- What moves: `instance-this-in-constructor`, `-this-in-arrow-def`, `-parameter-property`; table snapshots where a parameter written as
  `this.x = …` was open.

**4b, corrected at the build (2026-12-01, the coder's stop).** A constructor that only calls `super(…)` has its `this` relevant (it hands
`this` on, as a parameter handed to a call is relevant, TC2's rule, without looking into the callee), so its key holds the class being
built: the pinned digest of `Pair.constructor` in `calls/keyed.rs`'s `relevance_and_the_bind_record_on_keys` moves (it no longer shares
`second`'s key), and `class-as-value-named-by-type`'s `Sub.constructor` gets a digest (the same edges). Kept: a base constructor that
calls an overridden method needs it (`instance-this-in-constructor`). Relevance that looks into the base constructor is not built.

**Found at step 6 (2026-12-01): steps 1 to 4 have a hole, fixed before step 8.** A class's *field* holding a function can be written
anywhere, and §9 row 4 (a) reads its initializer as the whole answer (`engine/12-tc5.md`, "A reassigned field": three probes, all wrong).
A field's function must leave the value open; a method's does not. How exact to be (always open, or closed when nothing in the program
writes the field) is asked of the owner. Also owed: rows for the two `objects_opened` mutations (4a (d), 4b (e)), which were called
unobservable without a probe.

**Step 4c, as decided for the build (2026-12-01, D75).** A class field's function. Two prompts: 4c-1 and 4c-2 (values), then 4c-3 (where
the engine itself names the initializer, `field-engine-named`). Non-static fields whose initializer is a function the outline holds.

- **The fact**, `Sem::field_functions(class, name)`, per program, worked out when first asked: `FieldFunctions { last, all }`. Over the
  constructors from the class that declares the field down to `class` (`bases` reversed), each write `this.<name> = e` in order, starting
  from `{initializer}`. `e` gives functions when it is a name the checker resolves to project functions, a function that is a def, or a
  `c ? a : b` of these; anything else gives none. A **certain** write makes `last` the functions of `e`; any other adds them. `all` is
  the initializer and every write's functions.
- **Certain**: a plain `=` that is an expression statement directly in the constructor's block; no `return` before it outside nested
  functions; and before it nothing can have used the field: no `this` in an earlier statement other than as the object of an assignment's
  target, none in its own right side, none but such targets anywhere in the constructors above it in the chain, and none in a property
  initializer of those classes outside a function. Else it is a maybe. A write in an arrow inside the constructor is a maybe; in a
  `function` it is not a write of this field.
- **The value** is always open: other code may write the field, and it is not searched for (D60). So no program-wide search.
- `MemberOf::Field(init)` beside `Def`. `member()` of an instance: `last`, open. `this_of_target` takes a callee in `all`. `replaced`
  refuses a `Field` until 4c-3.
- **The table** writes an access that names one such field as `Expr::Field { object, name, class, init }` (`class` declares it), where it
  wrote `Def(init)`. Without `INSTANCES` it reads as `Def(init)` everywhere, so no off file moves. With it: the object's value when that is
  closed and all instances, through `member()`; else `last` of `class`, open, joined with `member()` of what is known. In a constructor
  body (`Flow::constructor`), for `this`: `all` in place of `last`, since the read may come before the write.
- **Limits, owed:** static fields; a field with no initializer; a constructor parameter (`new W(real)`) and a parameter's default (TC8);
  `obj[key] = …`. In the first the initializer alone is still drawn.

**4c, corrected at the review (2026-12-01, code `6c3237a`; built as 4c-4 and 4c-5).** The coder built 4c-2 as written above; the probes
found the rules above wrong in both directions. All of it is the reviewer's design.

- **`all` is not needed where a field is read.** A read before a certain write makes that write a maybe, so `last` is right at every read,
  in a constructor too (the coder's mutation (f) survived, for this reason). `Flow::constructor` goes; `all` stays for `this_of_target`.
- **Uses of the field the "certain" clauses missed** (wrong answers: `real` alone where the initializer runs too): an assignment whose
  target is a **setter**; **`super.x`**; a function handed to a call in a **property initializer**; a constructor **parameter's default**.
- **A field declared again in a subclass.** The chain starts at the furthest class that declares the name; each class's own initializer is a
  write, certain when nothing used the field before it. While `W`'s constructor runs, an `E` still holds `W`'s function; a key cannot tell
  that time from later, so when `W`'s constructor uses `this`, both. A method of the name above the field is what it starts as.
- **Too strict** (both shown where the write is certain): making a function runs nothing, and `bind` runs nothing. A right side is **inert**
  when it is a name, `this.k` (`k` not an accessor), a function, `a ? b : c` / `??` / `||` / `&&` of these (its condition without `this`), or
  `e.bind(...)` of one. An inert right side is no use, and a statement `this.k = <inert>` (`k` not a setter) is no use either.
- **Too little of `e`**: a part the layer cannot follow gives nothing and the others still give theirs (the value is open anyway): `?:`,
  `??`, `||` both sides, `&&` the right, `e.bind(...)` what `e` gives. Writes also through `(this as any).x` and `this["x"]`; `&&=`, `||=`
  and `??=` are maybes.
- **Limits, with rows**: a write through another name for `this` (`field-limit-alias`; also a destructuring target, `Object.assign`), a
  **method** written in a constructor (`field-limit-method`: `this.m = this.m.bind(this)` and `debounce(this.m)` keep the method right), a
  static field (`field-limit-static`).
- **4c-2 undid one of step 3's replacements** until 4c-3: a subclass **field** over a base **method** (`field-over-method`), since `replaced`
  refuses every `Field`.

**4c-3, as decided for the build (2026-12-01, code `4b2413b`).** Where the **engine** names a field's initializer, its edge is not drawn
when it cannot run (D75). Two ways, in `walk.rs`, both only where `found` has no open entry.

- **The receiver is closed and all instances** (`replaced`, step 3's rule). A member `Field(init)` takes part as a `Def` does when `init` is
  an engine def or overrides one; what it gives is `last` of that instance's class. With a `Field` among the members the rule acts only when
  some engine def is in none of the answers (else nothing would be removed, and the add-beside rule speaks). This also gives back
  `field-over-method`.
- **Any other receiver**, at a call whose callee holds an `Expr::Field`: the engine's `init` goes when it is not in `last` of `read.class`,
  the class that declares it. Every object of that class ran its constructor; one of a subclass did too, or declared the field again; an
  object literal ran none, and holds no `init`. The rest is the add-beside rule: the engine's other entries, then the members of the value.
- **Nothing left** (a certain write the layer cannot follow): one `Unresolved(function_typed_value)`, so the site keeps an edge. Otherwise no
  open mark is added beside: the engine's answer was not open here.
- **`field_read`**: closed and all instances **or object literals**, `member()` alone; `last` of the class joins only when the value is open
  or holds something else. (An object literal ran no constructor.)
- Counted `field_replaced`, listed with step 3's records (`Replaced::field`). `never_fewer_edges` cannot check that the removal is right; the
  rows do. For a field record (d) asks of `engine` what it asks today, of `by` nothing, and `by` may be empty when the site has an
  `Unresolved` edge.
- **`bind`'s arguments** run when the write does: they must be inert, a bare `this` allowed (`field-early-bind-argument`; a hole in 4c-5's rule).
- **Limit:** a hand-over (`run(w.write)`) is still drawn as the initializer (`field-limit-passed`).

**4c-3, reviewed (2026-12-01, `357e8f0`); 4c-8 decided.** The second way's "any other receiver" is dropped: it also speaks after `replaced`
declined. A receiver that is a closed instance of an unrelated class (`field-not-subclass-replaced`) holds no `init` either, as an object
literal does not. **More limits, with rows**: the field read through a name first (`field-limit-through-name`), a union of two fields
(`field-limit-union`); a tagged template (`` w.write`…` ``) is no call site of kind `Call` and shows both (probe, no row).

**The type questions, to be asked only when needed (6b, to be measured first).** Step 1 asks the checker for the class of every argument and every receiver
when a table is read. They are read in two places only: `key_of` (an argument whose value is exactly unknown and whose parameter is
relevant) and `this_of_target` (a receiver of which nothing is known, for a callee whose `this` is relevant). Asked there instead, the
answers are the same and most are never asked. Not built: first the measure of what they cost. **Measured (2026-12-02, `engine/12-tc5.md`): about 5 s and 160 MB on vscode; decided.** Asked
at the place of use, kept per program per `(def, site, slot)`, with today's rule; answers and digests do not change.
**Built** (`3949fe8`): the questions halved, a small part of the cost; the table build is the rest (`engine/12-tc5.md` "TC5 step 6b").

**The review before the tag** ([`13-review-before-the-tag.md`](13-review-before-the-tag.md), another session, 2026-12-02), **checked by the
manager the same day.** Its §2 holds: `needs::each_expr`, `relevance::relevant` and the counter scan `site_reads_many_sources` read every
site's callee and arguments, and `eval::solve` every row, so a site or a type made on first use is made at once. The manager's plan of the
morning (lazy sites, lazy variable types) is dropped. Two rows of its §1.2 rerun with `cli-tc5-6b`: the compiler's `createProgram --depth 1`
42-53 ms off, 188-196 ms on; V-NOC `Dashboard --depth 2` 35-36 ms off, 119-161 ms on (the review: 38/187, 33/124).

Its §3, probed with `cli-tc5-6b` (rows in `handoffs/ts-context-layer/fixtures-tc5/`, entry `main`):

| finding | row | today, on | verdict |
|---|---|---|---|
| 3.1 a spread before the argument | `trust-spread-before-object` | `f` alone, closed (without the spread: `f` and `function_typed_value`) | **wrong answer, confirmed** |
| 3.2 `None` read two ways | `field-base-unnamed` (a mixin base) | the engine's right `WithLog.<locals>.log` replaced by `function_typed_value` | **confirmed**: a right edge lost |
| 3.3 a project's own `bind` | `field-own-bind` | `real` alone; the same write with `factory(this)` keeps `W.write` beside | **confirmed** |
| 3.4 `Field` missing where `Def` is matched | `field-arrow-captures` | `cb()` open in one context; with a method in place of the arrow field, `a` and `b` | precision lost, honest; cause not checked |
| 3.5 `this` of a class member | `this-borrowed-method` | `f` beside `function_typed_value` | not a wrong answer |

**Found by the probes, the manager's own 4c-3 rule:** where the layer removes the engine's entry for an initializer, `last` can hold only part
of what the field holds: `this.write = c ? real : make()` (`field-named-partial`) and `this.write = real; if (c) this.write = make();`
(`field-named-maybe-partial`) draw `real` alone, closed. 4c-3 kept a mark only when nothing was left. Off draws `W.write` alone there, so
this is not worse than the engine; it is the removal claiming more than it knows. Where the layer does not remove (a maybe write of `make()`
alone, `factory(this)`), the default mode's gap stays as it is (D60: the engine names only the initializer).

**Step 6c, as decided (2026-12-02).** Three commits: the seven rows blessed with today's code; the fixes; §4.

- 3.1: `place_used` point 6: an argument after a spread among the call's arguments escapes.
- 3.2: `walk::replaced` reads `field_functions` = `None` as `field_replaced` does: the rule does not speak.
- 3.3: one test of "this is `Function.prototype.bind`" in `sem/flow.rs`, asked by the table and by `sem/field.rs` (`bound_of` goes). The
  third test by name, `sem/collect.rs` (the default mode's `binds`, D22), is not the layer's and stays: not checked.
- **Unfollowed**: `Given` says whether every part was followed; `FieldFunctions.unfollowed` whether `last` may hold a function the layer did
  not follow (a certain write sets it to its own, a maybe write adds its own). Where `replaced` or `field_replaced` removes an engine entry
  of a field that is unfollowed, the site keeps one `function_typed_value` beside what it draws (`or_function_typed_value`, which gave
  one only when nothing was left).
- 3.5: a row only.
- 3.4: a row, then a fix **inside 6c** (commit 6c-3; decided 2026-12-02, after 6c-1). The coder found the cause (it was "not checked"):
  `relevance.rs` (nested defs of the table) and `eval.rs` `reads_of_row` match `Expr::Def` only, and a class field's initializer has been
  an `Expr::Field` since step 4c, so `make` is given none of `W.write`'s needs. It is more than a precision loss: `calls::keyed::relevance_changes_no_edge`
  (relevance on and off draw the same edges) fails on the row, which the release CLI's off/on comparison could not show. So 6c-1 blesses the row
  with today's code and the test names it as an exception; 6c-3 adds the `Field` arm where `Def` is matched for a nested def (the two sites
  above, and `calls.rs`'s two checks if they need it), moves the row's on half to `a` and `b`, and removes the exception. The one visitor of §6
  still comes before TC6; this is the two-line fix, not the visitor.
- §4: `Sem::checker` answers `None` when a handle is held (the `debug_assert!` stays), counted per request as `checker_refused`; each of the
  twelve callers answers what it answers when it cannot say, and a site with no answer is `Unresolved(checker_busy)`. The digest check runs
  in every build and counts `key_digest_collision`.

**6c-2, two answers to the coder's stop (2026-12-02).** (1) `instances-off.txt` takes one line: `trust-spread-before-object` gains
`function_typed_value` there. That file is the layer before INSTANCES and holds TC4's trust rule, which fix 1 corrects; "never changed
since" in `calls/keyed.rs` gets that exception written in. (2) `library_bind` answers only **which** call is `Function.prototype.bind` (spelled
`bind`, declared in the library's `Function`, `CallableFunction` or `NewableFunction`) and gives what is bound. The argument count stays
with the table (`Reader::bound_function`: none, or one that is not a spread), since a bound argument shifts the parameters a key binds; the
field's `given` keeps its own rule (the arguments inert, a bare `this` allowed). So `(real as …).bind(null, this.use())` still gives `real`
to the field (`field-early-bind-argument` unchanged: `W.write` and `real`). The 3.4 fix became 6c-3 (`6896ce1`, another session) and §4 is 6c-4.

**6c-2 and 6c-4 committed (`225fd69`, `21505d0`), read by the manager; 6c-3's stop answered (2026-12-02).** The 3.4 fix moves one row in
`objects-off.txt` and `instances-off.txt` too (`field-arrow-captures`: `make` in two contexts, not one). Kept: those files are the layers of
TC3 and TC4, whose relevance read a nested def's needs through `Expr::Def`; step 4c wrote `Expr::Field` under every bit, which took this
from them unseen. Both tests' "never changed since" comments name 6c-3. The `Field` arm of `eval::reads_of_row` catches no mutation: probes
(`const f = new W().write` before `const h = cb` in the same body, and the same with an arrow) give the right tree with and without it, since
a closure's captures are read when it is called. It is kept, matched as `Def` is, until the one visitor of the review's §6 decides it for
both. Accepted as built: a refused checker leaves its `None` in the memos of `field_functions` and `static_class_at` for the session (counted;
each `None` is a safe answer); `callee_found` keeps the facts it had found. Not the layer's: a subclass that declares the field again with a
value that is not a function (`write = make()`) draws the base's initializer, on as off.

**Step 6c closed (2026-12-02, `9f638cf`; `engine/12-tc5.md` "TC5 step 6c as built"). Step 6d moves after the tag (owner, 2026-12-02: "the measurement can wait"), with the cost work of the review's §8 items 4–6.** It was: the measure of the review's §8 item 3. If a depth-2 request on vscode costs a second or more extra, "no table for a
def that is not walked" moves before the tag. Whether a def the budget cuts gets the open key, and whether the cost step goes before or after
the tag, are the owner's.

**Step 8, as decided (2026-12-02).** Two commits, so that what moves is only what a caller gets without naming a precision.

- **8a, nothing moves.** Every test that builds `Options` without naming a precision and pins the engine's answer names `Precision::Default`
  (layer 1's tests, the policy table, the scenarios' default trees, the session tests). Non-test code is not changed; the report lists each
  `Options::default()` in `src/` and what it serves.
- **8b, the flip.** `#[default]` moves to `Precision::Precise`; the variants keep their names (`Precision::Default` is "the engine's resolver
  alone", no longer the default: a rename would break a driver for a word). The CLI: `--precise` is still accepted (now what it does anyway),
  `--engine-only` asks for `Precision::Default`. No test moves except one that asserts the default value. Proof: on the compiler's
  `createProgram`, the new CLI with no flag gives the graph `cli-tc5-6c --precise` gave, and with `--engine-only` the one `cli-tc5-6c` gave with
  none, byte for byte. Then the tag notes (the manager drafts, the owner tags): the default trees changed; `Precision::Default` / `--engine-only`
  gives the old ones; context ids now carry digests in more nodes.

**8a committed (`b78fdeb`); 8b's stop answered (2026-12-02).** `Options` has no `Default`: `Options::new(marker)` set the precision, so 8b
changes its body to `Precision::default()` (signature unchanged), accepted. The CLI's own tests under `typescript-cli/tests/` run the binary
and named no precision: `budget.rs` pins the engine's trees and its budget, so its helper passes `--engine-only` (its no-flag test is renamed
for what it now checks). Nothing asserted the default (the mutation passed 601): 8b adds a unit test that `Options::new` gives
`Precision::Precise`, and a CLI test that no flag and `--precise` print the same graph for `scenarios/two-callers`. `--precise --engine-only`
together is a usage error, accepted. Measured by the coder: `createProgram --graph` prints 124 MB with the layer, 78 MB with `--engine-only`.

**TC5 closed (2026-12-02, `384f19e`).** Step 8 built (`b78fdeb`, `031b43f`, 8c `384f19e`): the layer is on by default. The phase rule
checked (`engine/12-tc5.md` "TC5 closed"). The tag that carries the layer is the owner's; after it: the cost work and 6d (the review's §8
items 3-6), the review's §6 (one visitor) before TC6, then TC6 (owner, 2026-12-02: tag first).

**`two-callers`, Python's answer.** §6's `[check]` "against Python's own answer" cannot be run here: Python has no scenario test, no
built CLI, and a build of the vendored ruff and ty does not fit the disk. Read from Python's rules instead: `w = JsonWriter()` is an
`Instance` with a `New` origin; `emit(w)` keys it `Opaque(JsonWriter)`; in `emit`, `w.write` is `member` step 3, `JsonWriter.write`
bound to that object. So Python's tree is §6's. The commit that writes the file says TypeScript wrote it, from these rules.

Next: [`10-tc6-return-values.md`](10-tc6-return-values.md)
