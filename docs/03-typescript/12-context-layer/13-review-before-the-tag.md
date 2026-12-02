# 03.12.13 A review before the first tag that carries the layer (2026-12-02)

```
the review
├── 1. the cost, measured again ──── the sweep hides what one request pays
│   ├── 1.1 what the sweep says, phase by phase
│   ├── 1.2 one request with a budget (measured)
│   ├── 1.3 why depth 1 is slow (read)
│   └── 1.4 what is not measured
├── 2. the cost plan of 2026-12-02 ─ why its two cuts do not work as written
├── 3. possible wrong answers ────── read, not run: each needs a fixture first
│   ├── 3.1 a spread argument moves the trust rule to the wrong parameter
│   ├── 3.2 "the field could not be followed" is read two opposite ways
│   ├── 3.3 `bind` is recognised by two tests, one of them by name
│   ├── 3.4 `Expr::Field` is missing where `Expr::Def` is matched
│   └── 3.5 the `this` of a class member that holds an object is never opened
├── 4. what fails only in a release build
├── 5. work done twice
├── 6. rules written twice
├── 7. what is solid
├── 8. an order to take them in ──── before the tag · next release · before TC6
└── 9. what was not checked
```

**What this is.** The owner asked a second session (not the manager of the run) for three things, at `33023d1` (code at `3949fe8`,
TC5 step 6b): look for patches that can hurt later, check the claim that the layer gets slower and heavier, and say whether the cost
plan the manager proposed is the right one. **Nothing here is fixed, and no code was changed.** Whether and when is the owner's and the
manager's.

**How each finding was checked.** "Measured" means I ran the release CLI kept at `3949fe8` and the numbers are quoted. "Read" means it
follows from the code and **I did not run it**: a finding that is only read can be wrong, so each one is a `[check]` and needs its
fixture before anything depends on it. Three parallel reads of the layer's files gave the first list; every line number quoted here I
then read myself.

**What was read:** `sem/flow.rs` whole; `walk.rs` 60–1005; `needs.rs` 1–284; `relevance.rs` 20–66; `eval.rs` 210–224 and 905–952;
`key.rs` 392–412; `trust.rs` 276–300; `sem/field.rs` 30–110, 248–262, 474–492; `sem/handed.rs` 120–200, 455–532; `sem/resolve.rs`
180–260, 331–404; `sem/mod.rs` 590–640, 888–912; `calls.rs` 414–510. The parallel reads covered the rest of `eval.rs`, `value.rs`,
`flow.rs`, `calls.rs`, `calls/keyed.rs`, `key.rs`, `trust.rs`, `relevance.rs`, `nested.rs`; what they said and I did not read again
is not in this file.

---

## 1. The cost, measured again

### 1.1 What the sweep says, phase by phase

The numbers already in `languages/typescript/engine/` (`ts-try.sh cost`: every def and file at depth 1, one process, layer on / off):

| on / off | TC3 | TC4 | TC5 |
|---|---|---|---|
| time, V-NOC | 1.02x | 1.23x | 1.19x |
| time, private | 1.35x | 1.68x | 1.48x |
| time, compiler | 1.58x | 1.83x | 1.88x |
| time, vscode | 1.28x | 1.54x | 1.68x |
| peak, V-NOC | 1.04x | 1.03x | 1.05x |
| peak, private | 1.14x | 1.23x | 1.29x |
| peak, compiler | 1.30x | 1.44x | 1.53x |
| peak, vscode | 1.16x | 1.28x | 1.42x |

So the claim holds: the peak rises at every phase on the three larger projects, and the time on two of them.

**Measured again** on the compiler's `createProgram` whole (`typescript-cli calls <compiler> src/compiler/program.ts --entry
createProgram --graph`, `/usr/bin/time -l`, peak memory footprint): 120–128 MB off, 177–197 MB on, about 1.55x. The same with the CLIs
kept at steps 1a, 4a, 4c-8 and 6b: 183–189, 189–191, 183–194, 177–196 MB. **Within TC5 the cost is flat on this entry**, and step 6b is
not faster on it (four interleaved runs of 4c-8 and 6b: 3.29–3.38 s and 3.31–3.40 s of user time; the two graphs are byte for byte the
same). The machine had 5.5 GB of swap in use, so the wall times are noisy; the user times and the `graph` times below were stable.

### 1.2 One request with a budget (measured)

The sweep makes every def an entry, in one process. Every table is then built once and its cost is spread over all the defs. A driver
does not ask that: it asks for one entry, often with a depth, and after an edit a `Session` refresh drops every table. So I measured
single requests. The time is the CLI's own `graph N ms` line of `--timing`: the analysis alone. (The wall time of a `--graph` run is
mostly the printing: 4.0 s off and 7.6 s on for `createProgram`, of which the analysis is 0.5 s and 1.7 s.)

| request | bodies walked, off → on | off | on | on / off |
|---|---|---|---|---|
| compiler `createProgram`, whole | 6,949 → 10,637 (10,771 contexts, 134 cut) | 0.52–0.54 s | 1.67–1.69 s | **3.2x** |
| compiler `createProgram`, `--depth 1` | 1 → 1 | 38 ms | 187 ms | **4.9x** |
| compiler `createProgram`, `--depth 3` | 281 → 291 | 151 ms | 904 ms | **6.0x** |
| V-NOC `Dashboard`, whole | 541 → 569 | 193–211 ms | 263–266 ms | 1.3x |
| V-NOC `Dashboard`, `--depth 2` | 18 → 18 | 33 ms | 124–126 ms | **3.8x** |
| V-NOC `TaskDetailPanel`, whole | 90 → 91 | 36–37 ms | 50 ms | 1.4x |
| V-NOC `TaskDetailPanel`, `--depth 2` | 31 → 31 | 25–34 ms | 45–48 ms | 1.6x |
| private `main`, whole | 5,923 → 6,455 | 756–770 ms | 1,386–1,414 ms | 1.85x |
| private `main`, `--depth 2` | 17 → 17 | 63–64 ms | 248–252 ms | **3.9x** |

Three runs each for the compiler's whole entry, two for the others, each a fresh process (nothing kept between runs).

**What it says.** A request with a depth budget pays four to six times the default, where the sweep says 1.2x to 1.9x. And a whole entry
on the compiler pays 3.2x, not 1.88x: the sweep stops at depth 1, so it never walks a def in a second context, and a whole entry walks
10,637 bodies where the default walks 6,949.

In a `Session` the tables are kept until the next refresh, so a second request over the same code pays less. The first request after
each edit pays what the table shows.

### 1.3 Why depth 1 is slow (read)

The entry itself has no context, and its own answers do not move. The cost is in the calls it makes:

1. For every call into project code the walk makes the key the callee would be walked with (`walk::key_of`). It asks for **the callee's
   table** first (`walk.rs:369`, `World::flow`), then which of its parameters matter (`World::relevant`), then what it captures
   (`captured_of`, which ends in `World::needs`).
2. `relevance::relevant` reads the callee's whole table, and for **every def named in it** asks `world.needs(handle)`
   (`relevance.rs:54–62`). `needs::component` begins with `world.flow(def)` (`needs.rs:66`), so each of those defs gets a table too: the
   callees of the callees.
3. A def nested in another brings the tables of every nested def it can reach by name (`needs::component`, `named`).
4. Building a table (`Sem::flow`) also reads that def's body (`Sem::body`: its call sites, the accessor sites' resolution) and its
   hand-overs (`handed_over`), which the default mode pays only for a body it walks.

So a walk of one body builds tables two levels out and more, and then the budget cuts those defs without walking them. A cut def is
continued later from its def, not from its context (D63), so the key that was paid for only names the node.

The numbers fit this reading: the 150 ms the layer adds at depth 1 on `createProgram` is what walking 281 bodies costs with the layer off
(151 ms at `--depth 3`). **Not counted directly:** how many tables one request builds needs a counter in the code (§8, item 3).

### 1.4 What is not measured

- vscode, with a budget or whole (the machine was swapping). It is the project where a budgeted request can cost seconds.
- How the extra time at depth 1 splits between the callees' tables (1–2 above) and the entry's own nested defs (3).
- **Where the extra peak memory is.** `engine/12-tc5.md` says the tables are the cost. For time that is measured; for memory it is not:
  nobody has told the tables' own bytes from what the checker keeps because the table asked it (`vars` asks the type of every declared
  variable, `get_type_of_symbol`, and the checker keeps every type it makes). On the compiler the extra is about 68 MB for 7,018 tables.

## 2. The cost plan of 2026-12-02

The manager's plan B: (a) read a call site's callee and arguments only when a walk asks for that site, as step 6b did for the static
class; (b) ask a variable's type only for the variables that are used. Estimate: 2–3 coder prompts.

**(a) is not step 6b's pattern.** In 6b the question was asked at single slots. A site's callee and arguments are read by whole-table
readers, as soon as a def is touched:

- `needs::each_expr` (`needs.rs:264–283`) visits every site's callee and every argument. `needs` was asked for 6,984 of the 7,018 tables
  of `createProgram`.
- `relevance::relevant` (`relevance.rs:42–58`) does the same, for every callee a key is made for (6,384).
- `walk::site_reads_many_sources` (`walk.rs:171–176`, `630–640`) reads the callee and every argument of every site in every context,
  **only for a counter** (`variable_assigned_more_than_once`, the ceiling of step 2b, which was not built: D67).

A value kept per site and made on first use would be made at once by the first of these.

**(b) has the same obstacle.** `eval::solve` evaluates every row of a body at the first read of any variable of it; `needs::reads`
(`needs.rs:162–168`) reads `capable` of a row of **another** def's table for every `Expr::Var`; `trust` reads it too. And nearly every
declared variable is used by the code: "used" has to mean "read by something the layer evaluates", which is what relevance works out for
parameters and nothing works out for rows today.

**Neither cut touches §1.3.** A table is still built for every def a key is made for, and for the defs it names.

**"Memory comes down, since tables are kept" is not established** (§1.4, last point).

**What I would do instead** is §8: measure first, remove the work done twice (§5: no rule changes), then a designed step so that a def
that is not walked gets no full table. Lazy sites and lazy types are decided after that, from the new numbers.

**A trap for any "nothing may move" step.** Several counters count evaluations, not sites: `object_opened_by_method`, `value_widened_*`
and `module_reads_module` are noted on each `eval`, and the walk evaluates one site's callee and receiver up to three times (§5). A
step that keeps or delays a value moves those counters while every edge stays. The byte-for-byte check of the sample graphs has to
compare the edges, or expect the counters to move.

## 3. Possible wrong answers (read, not run)

Each of these is a `[check]`. The fixture comes first: if the row prints the right tree, the finding is closed with the row kept.

### 3.1 A spread argument moves the trust rule to the wrong parameter

`[check]` **The program.**

```ts
function f() {}
function other() {}
function g(a: unknown, b: unknown, c: { onDone: () => void }) {
    c.onDone = other;
}
function caller(pair: [unknown, unknown]) {
    const o = { onDone: f };
    g(...pair, o);
    o.onDone();
}
```

**What the code does, as read.** `Reader::place_used`, point 6 (`sem/flow.rs:846–858`), takes the place of the reference among the
written arguments: `o` is argument 1. It does not look for a spread before it. `trust::parameter` (`trust.rs:283–299`) then reads
parameter 1 of `g`, which is `b`. `b` is not written through, so `o` stays trusted and complete, and `o.onDone()` would draw `f` alone,
closed: `other` is missing and nothing marks the site. At run time `o` is `c`.

**What I would do.** In point 6, an argument after a `SpreadElement` escapes (the binding of a key already knows `Arg::spread`). One
row: `trust-spread-before-object`.

### 3.2 "The field could not be followed" is read two opposite ways

`[check]` `Sem::field_functions` answers `None` when the name is a field and no class of `bases` declares it (`sem/field.rs:65–71`), and
when a class of the chain has no node.

- `walk::field_replaced` reads `None` as **keep the engine's entry** (`walk.rs:929–930`, `is_none_or`).
- `walk::replaced` reads the same `None` as **the field holds nothing** (`walk.rs:818–820`, `unwrap_or_default`). With `field` set the
  rule then acts (`walk.rs:844–848`: an engine def is in none of the answers), takes every engine entry away, and the site is left with
  one `Unresolved(function_typed_value)`.

The candidate program is a field that comes from a base the layer cannot name:

```ts
type Ctor = new (...args: any[]) => {};
function WithLog<T extends Ctor>(Base: T) {
    return class extends Base {
        log = () => {};
    };
}
class Plain {}
class C extends WithLog(Plain) {}
function run(c: C) {
    c.log();
}
run(new C());
```

Not read: whether `member_of_class` says `Field` for `log` on `C` here; the fixture decides. The two readings of one `None` are certain.

**What I would do.** In `replaced`, a `None` returns `None` (the rule does not speak), as `field_replaced` already reads it. One row.

### 3.3 `bind` is recognised by two tests, one of them by name

`Reader::bound_function` (`sem/flow.rs:1349–1389`) accepts `f.bind(x)` only when the checker's resolved signature is `bind` of
`Function`, `CallableFunction` or `NewableFunction`, declared outside the project. `bound_of` (`sem/field.rs:482–489`) accepts **any**
call spelled `e.bind(…)`, and `given` (`sem/field.rs:253–262`) then says the write gives what `e` gives, inert when the arguments are
(a bare `this` allowed).

`[check]` So a project's own `bind` (a registry, an event bus) is read as `Function.prototype.bind` in a constructor's write, and not
in a table. A program to try:

```ts
class Registry {
    bind(owner: object): () => void {
        return () => {};
    }
}
class W {
    write = () => {};
    constructor(registry: Registry, cond: boolean) {
        this.write = cond ? real : registry.bind(this);
    }
}
function real() {}
function use(w: W) {
    w.write();
}
use(new W(new Registry(), true));
```

If the write is judged certain with `last = [real]`, the function `registry.bind(this)` returns is lost with no mark. Not read: what
`given` says of `registry` (a parameter); the fixture decides.

**What I would do.** One test of "is this the library's `bind`", in `sem`, asked by both.

### 3.4 `Expr::Field` is missing where `Expr::Def` is matched

Step 4c made the table write `Expr::Field` for an access that names a class field's initializer, whatever the capability bits. A field
read "still names the initializer", and `needs::named` was changed for it (`needs.rs:186–190`). Two other places that match `Expr::Def`
by shape were not:

- `relevance.rs:54–58`: `if let Expr::Def(handle) = expr` collects the nested defs whose needs make a row a sink.
- `eval.rs:931–935` (`reads_of_row`): `Expr::Def(def) if captures` gives the rows a def's captures read; a `Field` falls to `_ => {}`.

`[check]` A program to try: `function make(cb) { class W { write = () => cb(); } const w = new W(); w.write(); }`. If `cb` is no longer
relevant, it leaves the key of `make`.

This is §6's hazard in one example.

### 3.5 The `this` of a class member that holds an object is never opened

`eval.rs:217–223`: the body's own `this` is opened only when `flow.this_uses` is `Some` and escapes. `this_uses` is `None` for a class
member (`Reader::this_uses`: `Some` only for a function and for a member of an object literal), so `None` is read here as "does not
write through `this`". `changed_by_methods` reads the same `None` as "may write" (reported by a parallel read; I read only the first).

`[check]` It needs an object literal that holds a class's method and is called through the literal. Rare; the last to probe.

## 4. What fails only in a release build

Two invariants are held by `debug_assert!`, which a release build compiles out:

- **A second checker handle waits for ever** (`sem/mod.rs:897–903`; the comment says so). Twelve functions take a handle; the rule
  "ask before a checker is held" is kept by call order and comments (`sem/field.rs:64`). Today's paths are clean as far as they were
  read. One later call on a path no debug fixture reaches is a hang, and the cancel cannot stop it. Not run: that the engine really
  waits.
- **Two keys of one request with one digest** (`key.rs:401–408`): the check exists only under `debug_assertions`. In a release build
  `Graph::new` merges the two contexts and says nothing.

The Rust analyzer ships with debug assertions on (D48). Here I would make the first a real check that answers `None` and counts, and the
second a real check that counts (`Stats.language`).

## 5. Work done twice

None of this changes an answer; each is time, and some is memory. All read.

| what | where | how often |
|---|---|---|
| the callee of a site is resolved twice, two ways | the engine's answer (`callee_with_facts`), then the table's `expr_of` through `functions_named` | every site |
| one identifier's symbol is looked up up to four times | `param_index`, `functions_named`, `classes_named`, `var_of` (`sem/flow.rs:1491–1522`), each `get_symbol_at_location_exported` | every name in a callee, an argument, an initializer |
| a body's hand-overs | `Sem::flow` (`sem/flow.rs:196`), then `walk::body_of` (`walk.rs:123`); `handed_over` keeps nothing | once per table, then once per context |
| engine answers that are facts of (def, site) | `callee_with_facts` (`walk.rs:163`), `fits` (`walk.rs:496`): no memo in `Sem` | once per context: 10,637 walks for 6,949 defs on `createProgram` |
| the def's tree is walked four times for one table | `written_identifiers`, `declarations`, `referenced_identifiers`, `this_uses`, after the `Collector`'s walk in `Sem::body` | every table |
| a nested def's code is walked again by each def around it | `written_identifiers` and `referenced_identifiers` enter nested defs | by depth of nesting |
| one site's callee and receiver are evaluated up to three times | `walk.rs:796` (`replaced`), `308` (`this_of_target`, per target), `938` (`field_replaced`), `672` | sites with a receiver |
| `this` of a call is worked out, then dropped when it is not relevant | `walk.rs:226`, then `walk.rs:396` | every call target |
| the callee and every argument scanned for one counter | `site_reads_many_sources` (`walk.rs:171–176`) | every site, every context |
| a table built to read one field the outline has | `needs.rs:66–70` and `193–195` read only `around` | every def named |
| an object's members copied on every read | `calls.rs:503` (`object(id).clone()`) | every `x.k` the layer reads |

The profile of 6b shows `core::hash::sip` and `RandomState` among the 25 heaviest with the layer on and not with it off (about 3% of
the working samples): the layer's maps use the default hasher on keys that are numbers and pointers. `rustc-hash` is in the lockfile.

## 6. Rules written twice

These are where the next bug comes from, not where the time goes.

- **What is inside an expression** is written in about six matches that must agree by hand: `needs::each_in`, `relevance::Marks::atoms`,
  `eval::reads_of_row`, `walk::holds_name`, `walk::reads_many_sources`, `sem/flow.rs` `reads_a_name`. Each match is exhaustive, so a new
  variant forces a decision in each, but not the same decision: §3.4 is that drift, one step after the variant was added. TC6 adds more.
- **`bind`** (§3.3).
- **`resolve_from_env`** is three rules chained by early return: `replaced`, then `field_replaced`, then "add beside the engine's
  answer" (`walk.rs:662–716`). `acts` (`walk.rs:844–848`) exists so that the next rule speaks. The add-beside block is written twice
  (`walk.rs:677–715` and `943–990`) although `members` says it is "the one place", and the `already` filter three times (`walk.rs:680`,
  `790`, `946`). §3.2 is a drift between two of the three rules.

## 7. What is solid

- The trust rule is an allowlist: a form the table does not list escapes (`place_used` ends in `found.escapes = true`), and a type met
  too deep is capable.
- Matches on `Expr` and `One` have no `_` arm where a decision is made.
- No hash map is iterated into output or into a digest; a digest does not depend on the order keys were interned in, and its bytes are
  pinned by tests.
- No panic on input-shaped data was found in non-test code; walks keep their own stack; the solve's rounds are capped and counted.
- No TODO, "for now" or workaround markers in the layer's files.
- The patched-exception shape is in two places only: the field rules (`sem/field.rs`: certain, inert, used) and `resolve_from_env`.

## 8. An order to take them in

My recommendation to the owner: **fix what can give a wrong answer or a hang, tag, and take the cost in the next release.** The cost
makes an answer slower, not wrong; `Options::precision` turns the layer off per request; on V-NOC the extra is small in absolute terms
(60 ms on `Dashboard` whole, 90 ms at depth 2). Nothing below changes a qualname, and context ids carry a version.

**Before the tag (step 8):**

1. One fixture each for §3.1, §3.2, §3.3 (then §3.4, §3.5), written as rows first; fix the ones that print a wrong tree.
2. §4: the two `debug_assert!` made real checks.
3. The measure, written down: single entries whole and at `--depth 1`, `2`, `3`, off and on, on the four projects, beside the sweep in
   `ts-try.sh cost`; a counter of tables built against bodies walked; one probe that tells the tables' bytes from the checker's.
   **If a depth-2 request on vscode costs a second or more extra, item 5 moves before the tag.**

**Next release:**

4. §5, as one step with no rule change (the sample graphs' edges byte for byte).
5. No full table for a def that is not walked. Two directions, to design: answer "which parameters matter" from the signature when no
   parameter is capable and the def is not nested (no output changes); or give a def the budget is about to cut the open key (the
   frontier's node names change: the owner's yes, and the solver in core has to say what it will cut).
6. Measure again; only then decide lazy sites and lazy variable types (§2).

**Before TC6:**

7. §6: one visitor for "what is inside an expression"; the three rules of `resolve_from_env` as one function with one add-beside block.

## 9. What was not checked

- No finding of §3 or §4 was run. No fixture was written.
- vscode was not measured.
- The tests of the layer were not reviewed (`tests/`, `sem/flow/tests.rs`, the test halves of `eval.rs`, `calls.rs`, `keyed.rs`).
- From the parallel reads, not read again by me and so not findings here: a parameter with a default that reads a row missing from the
  solve order; body counters that depend on which context is walked first; `describe` linear in a file's defs; an uncounted widening in
  `field_value`; `Caps` having no free bit; `{...x}` counted as no use of `x` although the copy is shallow; a cast through a data type
  hiding a write. Each is worth a look by whoever takes §8.
