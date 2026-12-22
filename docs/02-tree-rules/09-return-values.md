# Note: what a context returns (TC6, and Rust's RC4)

Status: **approved 2026-12-11 (D91: yes to the five questions of §10). Nothing built; step 2 prompt given.** Amended the same day after Fable's review
(`~/.claude/projects/…/handoffs/ts-tc6/from-fable-01-note-review.md`, not in git): the joins and merges of a group (§5 rules 4a, 4b), what a walk counts (§5.1), a cut asked many times and what
the limits count (§6), what a language may keep (§6.1), the round cut named `MaxRounds`, the rule of two said as it is (§3), RC4 aligned.

TC6 step 1 ([`03-typescript/12-context-layer/10-tc6-return-values.md`](../03-typescript/12-context-layer/10-tc6-return-values.md) §3).
Whichever of TypeScript and Rust got here first writes the note; TypeScript did. Written from reading `core/analyzer-core/src/solve.rs`,
every `impl Lang` (core's toys, `analyzer-testkit/src/toy.rs`, Rust, Bend, TypeScript), TypeScript's `calls.rs`, `eval.rs`, `sem/flow.rs`,
`relevance.rs`, Python's `interp/solver.rs` and `interp/defer.rs`, and Bend's `eval.rs` and `calls.rs`. Every `[check]` is a claim to verify
while building.

## 1. Why

To draw `pick().write()` inside `main`, the walk of `main` needs what `pick` returns, **during** its own walk. Core's solver cannot give
that: `Lang::walk` returns the sites, and the solver visits the callees afterwards, breadth-first (`solve.rs` `graph_within`). `Summary` has
no return value. In TypeScript today `sem/flow.rs` writes every call used as a value as `Expr::Unknown` (`expr_of`, the `CallExpression`
arm), `await` is not looked through, and `Flow` has no `returns`.

What it is worth (TC0's N8, `languages/typescript/engine/06-tc0-counts.md`): of the `function_typed_value` edges that come from a call's
result, project functions are 978 of 1,007 in the private codebase and 1,609 of 1,616 in the TypeScript compiler. In V-NOC they are 33 of
799 (the rest are library-made, TCL's and the stubs').

## 2. What is there today, in three places

| | Python (`interp/solver.rs`, `defer.rs`) | Bend (`bend-analysis/src/eval.rs`) | Core (`solve.rs`) |
|---|---|---|---|
| who walks a callee for its value | the solver, on demand, depth-first (`Solver::get`) | the language, in its own worklist beside core's solver (`eval::Run`) | nobody |
| asked while in progress | `Pending`; a replay reads it as empty (round 0, `defer.rs` `no_values`) | the value so far, which starts as data (`Run::meet`) | — |
| groups | the lowest running depth a walk read; a union-find of heads (`Heads`); joins (`reader_joins`, `Resolved::Joined`) and merges (`Resolved::Merged`, `park_all`) | none: a reader list per cell, re-run until no cell grows | — |
| rounds | `resolve_group`, at most 32 (`max_rounds`), then `Unknown`, `Gaps::CYCLE`, `rounds_capped` | at most 64 evaluations per cell, then every cell top, `return_in_cycle` | — |
| kept before final | nothing (`Parked`, `Resolving`) | nothing (written at the end of the request) | — |
| counts of a walk | — | recorded per evaluation and counted only when the solver walks the context (`lang.recording`, `Kept`) | — |
| too deep | cut (`Cut::Stack`, `max_stack` 256) | not cut: queued past `MAX_NEST` 64, answers "nothing yet", evaluated later | — |
| limits, cancel | `cost_limit` before every walk: stack, contexts, per function, deadline; a cut is marked on the reader (`reader_read_cut`) and never reused | **none**: the worklist never looks at `Cancel`, `Limits` or `Budget` | before every walk the BFS makes |
| size | ~540 + ~150 lines | ~200 lines of code | — |

Bend is shape (a) of §3, and it shows the cost the plan predicted: its value walks are outside `max_contexts` and the cancel. Python is
shape (b), but its machine parks walks and replays recorded operations, because a Python walk executes statements and cannot simply be run
again. A TypeScript (and Rust) walk reads a `Flow`, which is data: **running the walk again is the whole replay**. So core takes Python's
rules and none of its parking.

## 3. The decision asked: (b), the solver answers

| | (a) the language keeps its own table | (b) the solver answers "what does this context return?" |
|---|---|---|
| core | unchanged | `Lang` gains `type Ret` and `type Counts`; `Summary` gains `returns`, `counts`, `cut`; `walk` receives a handle |
| limits, cancel, counters | the value walks are outside them (Bend today) | one counter, one cut, one cancel |
| a body walked | twice, or a second memo beside the solver's (Bend's `Kept`, V10b, exists to undo that) | once: one walk gives the sites and the value |
| cycles | each language writes its own | once, in core, tested on a toy |
| who uses it | one language | TypeScript at TC6, Rust at RC4, Bend if it moves (§9) |

**Recommended: (b).** On the rule of two, said as it is: Python and Bend have return values, each in its own solver, and neither will
call this code. **The code written in core is new and has one user (TypeScript) until Rust's RC4.** What the rule of two buys here is that
the *rules* are proven twice (Python's on four projects, Bend's on its demos); the code is checked by the toy tests of §8 and by TypeScript.
RC4 §5 ([`04-rust/05-context-layer/06-rc4-values-across-calls.md`](../04-rust/05-context-layer/06-rc4-values-across-calls.md)) reached the
same table and the same recommendation; its "asked while in progress answers `None`, RC6 turns that into the fixpoint" is replaced by §5
here (no `None`, the fixpoint at once), and RC4 says so.

## 4. The shape in core

```rust
pub trait Lang {
    type Func: Copy + Eq + Hash;
    type Key: Clone + Eq + Hash;
    /// What a context gives back. `()` for a language without values.
    type Ret: Clone + Eq;
    /// What one walk counted (§5.1). `()` for a language that counts nothing per walk.
    type Counts;
    fn describe(&self, f: Self::Func) -> DefInfo;
    fn digest(&self, key: &Self::Key) -> [u8; 16];
    /// "Nothing yet": the value of a context asked for while it is walked (§5 rule 1). `()` for a flat language.
    fn pending(&self) -> Self::Ret;
    /// The value of every member of a group past the round cap (§5 rule 5): the language's widest.
    fn widest(&self) -> Self::Ret;
    fn walk(&self, f: Self::Func, key: &Self::Key, ask: &dyn Ask<Self>, cancel: &Cancel) -> Summary<Self>;
    /// Add what a walk counted: called once for each context drawn (§5.1, amended).
    fn count(&self, counts: &Self::Counts);
}

/// What a walk may ask the solver.
pub trait Ask<L: Lang + ?Sized> {
    /// What `(g, key)` returns: final, or inside a cycle the value so far. `None` when the walk of `g` was cut: the asker is
    /// marked as having read a cut (§6), by the solver, and treats the value as unknown.
    fn returns(&self, g: L::Func, key: &L::Key) -> Option<L::Ret>;
}

pub struct Summary<L> {
    pub sites: Vec<SiteCalls<L>>,
    pub returns: L::Ret,
    pub counts: L::Counts,
    /// `None`: complete. `Some(why)`: cut by a cancel, or it read a callee that was cut (§6). Replaces `complete: bool`.
    pub cut: Option<Cut>,
}
```

The cuts: the round cap is the existing `Cut::MaxRounds` (`graph.rs`: "a fixpoint over a group of recursive functions stopped at its
round limit", which Python marks today, `interp/core_graph.rs`); the nesting cap is new, `Cut::MaxNesting`. `[check]` (mine, on V-NOC): a reason reaches the
wire as a string (`Cut::as_str`), and whether the driver accepts one it does not know is not checked.

Five changes to every `impl Lang` (core's toys, testkit's toy, Rust, Bend, TypeScript): `type Ret = ()`, `type Counts = ()` (or the
language's own, §5.1), `pending`/`widest` return `()`, `walk` takes `&self` and an `ask` it never calls, and `Summary::complete(…)` gives
`returns: ()`. The three languages keep their walk state in `RefCell`s already; core's toys and TypeScript's `#[cfg(test)] walked` push to
a plain `Vec` and move it into a `RefCell`. That is the whole cost of the change for a language that does not use it.

`Summary::cut: Option<Cut>` replaces `complete: bool` because today a summary that is not complete is reported as
`cancel.reason().unwrap_or(Cut::Cancelled)` (`graph_within`): with return values a context can be incomplete because a callee was cut by
`max_contexts`, and it must say so.

> **🦀 Rust note: why `walk` becomes `&self` and the handle is `&dyn Ask`.** The solver owns the language (`Solver { lang, memo, … }`)
> and calls `self.lang.walk(…)`. If `walk` took `&mut self`, the language would be borrowed exclusively for the whole walk, and the handle
> could not walk a callee (that needs the language again) until the outer walk ends. A **shared** borrow (`&self`) can be handed out any
> number of times at once, so the outer walk and the inner one can both hold `&L`. What each walk changes sits behind `RefCell`, which
> checks the "one writer at a time" rule while the program runs instead of at compile time. The memo gets the same treatment: the handle
> keeps it in a `RefCell` and borrows it only for a lookup or an insert, **never across the inner walk**, or the inner walk's own insert
> would panic with "already borrowed". `&dyn Ask<Self>` (a trait object) rather than a generic parameter keeps `walk` one function per
> language instead of one per handle type, and lets TypeScript pass the handle down through its `&dyn World` (`eval.rs`), which is a trait
> object already.

The other way the plan named (`walk` lends `&mut self` back for the inner call, a reborrow) is not taken: TypeScript evaluates through
`&dyn World`, a shared reference, and it would have to thread a `&mut` through every `eval` arm.

## 5. The rules

The solver keeps a **stack** of the walks in progress: the walk the breadth-first loop started is at depth 0, and every walk made for a
value is one above its asker. Each frame remembers the lowest depth its walk (or anything it asked) read while that depth was still running.

| | Rule | From |
|---|---|---|
| 1 | Asking for a context that is **on the stack** answers its value so far, which starts as `pending()`: data, "nothing yet", never unknown. The asker's frame records that depth | Python round 0; Bend `Run::meet` |
| 2 | A walk that ends having read only finished contexts (lowest depth = its own) is **final**: its summary goes into the memo. A walk is a group's head only when something read its own depth while it ran; a walk that read nothing running is final (as Python, step 2b) | Python `finish_alone` |
| 3 | A walk that read a lower running depth is **parked** under that frame, with its summary as the value so far; nothing goes into the memo. Reading a parked context answers its value so far and records its head's depth | Python `Parked`, `read_group_member` |
| 4 | When the head of a group finishes, the group (head + parked members, in the order they were met) is **walked again**, every member, until no member's `returns` and no member's sites change and no member joined. Then all of them go into the memo at once | Python `resolve_group`, `set_current` |
| 4a | **Join.** In a round, values have grown, so a member may ask a context it did not ask before. A context never met is walked on top of the stack; if it reads a member of the group in its rounds, it is parked under the group's head and is a member from the next round on. A join counts as a change | Python `joins`, `reader_joins`, `Resolved::Joined` |
| 4b | **Merge.** In a round, a member reads a context still running **below** the group's head: the group is part of a larger cycle. Its rounds stop; every member is parked under that lower frame, and that frame's group walks them in its own rounds | Python `Resolved::Merged`, `park_all` |
| 5 | It ends because a value is finite (TypeScript: at most 8 members, nested at most 2, `Wide` absorbs). Backstop: 32 rounds; past it every member's value is `widest()`, each member's summary is cut `Cut::MaxRounds`, counted in `stats.cuts` where it is drawn, as every cut | Python `max_rounds`, `Gaps::CYCLE` |
| 6 | Reading "nothing yet" answers "nothing yet": a call of data returns data, a member of data is data. **This is the language's rule**, not core's, and every TypeScript `eval` arm must keep it ([`10-tc6`](../03-typescript/12-context-layer/10-tc6-return-values.md) §3.1 row 4). An early unknown would stick and depend on the order | Python's replay |

A group exists only while a breadth-first step is running: at depth 0 the stack is empty again, every group is settled, and the BFS sees
only final summaries. A context the BFS reaches later that a value walk already put in the memo is a reuse (`reuse_hits`), not a walk.

Group heads are found as Python finds them: a parked context points at its head, and a head that is itself parked later (4b) points
further down. A chain of `Vec<Option<usize>>` followed to its end, with path shortening, is about 30 lines: neither `petgraph` nor `ena` is
in core's lockfile (only Rust's has them), and a strongly-connected-parts pass needs the whole read graph, which a depth-first request
never has. **Rules 4a and 4b are most of Python's solver** (its other ~500 lines), not the heads; step 2 is sized for them.

> **🦀 Rust note: why "start empty and repeat" gives one answer.** Each context's value is a box that can only gain members. Start every
> box empty, walk, and walk again whoever read a box that grew. Boxes only gain and there are finitely many members, so it stops; where it
> stops is the smallest set of boxes that agrees with the code, and there is only one smallest. Starting a box as "unknown" (the largest
> value) breaks that: whoever is read first keeps "unknown" for good, and which one that is depends on where the request entered.

### 5.1 What a walk counts

With rounds a context is walked several times, and a round-0 walk sees "nothing yet" where the last round sees a function: it can count a
`callee_undefined` or an emptied site the final walk does not have. Today TypeScript writes its counts into the language as it walks
(`note_walk`: "one for each walk, since each walk of a def is its own context"; `emptied`, `replaced`, `handed`), and `first_walk`
(`calls.rs`, a `Cell`) is set at the start of a walk and put back to `true` at its end, so a nested walk would overwrite the outer walk's.

The rule: **what a walk counts travels with its summary** (`Summary::counts`) **and is added once, by the solver calling `Lang::count`, for
a summary that becomes final** (rule 2, or the last round of rule 4). A walk whose summary is thrown away (an earlier round, a parked walk
that merged) counted nothing. State that belongs to one walk (`first_walk`) becomes a value of that walk, not a field of the language.
**Amended 2026-12-22 (step 9b): added when the breadth-first loop draws the context**, once per request, as `stats.cuts` is (§6), and
never for a context walked only for its value. "When it becomes final" counted those too, so a depth-1 request reported 109 origins for 21
edges (`languages/typescript/engine/16-tc6.md`).
Bend already does this by hand (`lang.recording`, counts kept with `Kept` and replayed when the solver walks the context).

What stays in the language, written during a walk, is only what does not depend on a value: the per-program memos (`Sem::flow`,
`needs`, `relevant`, `trust`) and the key table. `[check]` in step 3: every other `RefCell` of `TypeScript` written inside `walk` is either
moved into `Counts` or shown not to depend on an `ask` answer.

## 6. Limits, cancel, budget

| Question | Answer |
|---|---|
| a value walk and the cost limits | `max_contexts`, `max_contexts_per_function` and the cancel are looked at **before every walk**, value walks and the walks of a round included, exactly as before a BFS walk. Every walk counts in `stats.walks` and against `max_contexts`: a round is cost |
| what `max_contexts_per_function` counts | the distinct contexts of the function that this request **read**, drawn or asked for a value, walked or taken from the memo. A context walked again in a round is not a new one. That keeps the rule of the test `max_contexts_per_function_counts_reads_so_a_warm_memo_cuts_the_same` |
| a value walk and the budget | **it does not count toward the budget**. A budget says how much of the tree the request wants drawn; a caller's own edges must not depend on it, or a tree cut by a budget and continued would differ from the tree asked for whole (README rule 9) |
| `max_depth` | stays the depth of the drawn tree. A value walk has its own cap, the stack: **`max_nesting`, default 64** (Bend's `MAX_NEST`; Python's `max_stack` is 256). Past it the walk is cut, `Cut::MaxNesting`, as Python does. Bend does not cut there: it queues the context and answers "nothing yet". Not taken: in a depth-first solver that is another round machine beside rule 4 |
| a callee that was cut | `returns` answers `None`; the solver sets the asker's summary `cut` to the callee's reason. In a group: if any member read a cut, every member is cut (Python `settle`) |
| a member cut only by the round cap | its askers read `widest()`, not `None`, and are **not** marked: `MaxRounds` is a precision limit, the member carries the mark (rule 5) and the asker's own walk is complete for what it read. Every other cut answers `None` and marks the asker (step 2b, 2026-12-11) |
| a cut context asked many times in one request | **kept for the rest of the request**, with its reason, and answered `None` at once: a context cut by `max_contexts` or a cancel would be cut again, and walking it again at every ask (with everything above it that read it) is cost for nothing. Not kept across requests: the next request walks it again, as today. A context cut by `MaxNesting` is kept too, so the answer does not depend on how deep the next ask comes from (deterministic either way; simpler) |
| counters | `stats.walks`, `stats.cuts` (with `MaxRounds`, `MaxNesting`, counted where a context is drawn, as today), new `Stats::value_walks` (walks made for a value; left out of the serialized output when 0, so no flat output moves). The groups capped, the largest group and its rounds are in the step 5 measure, not in `Stats` |
| the order of visits | depth-first where a value is needed. Which contexts a cost limit cuts can differ from today **for a language that calls `ask`**. Still deterministic (source order). A language that never calls `ask` visits exactly as today |

`[measure]` in step 5, on the TypeScript compiler and on vscode, in a **debug** build on a **32 MiB** thread (the driver's,
[`../03-typescript/10-review-fixes.md`](../03-typescript/10-review-fixes.md) §7): how often `MaxNesting` is met, the deepest stack, the
largest group and its rounds. 64 is a first value to measure, not a decision.

### 6.1 What a language may keep

`returns` gives the final value or the value so far, and the language cannot tell which. So: **a language keeps nothing, beyond one walk,
that depends on an `ask` answer.** Anything that would is a context of its own, asked through the handle, so the solver's rules (value so
far, rounds, nothing kept before final) cover it.

TypeScript has one such thing today: the env of a file's own code (`modules`, an `Rc<Env>` per def, kept for the request; its variables
solved once through `env.vars.get_or_init`, `eval.rs` `row_of`). With `export const api = createApi()` that env would depend on `createApi`'s
value, so (1) a value so far would be kept for the whole request, and (2) `createApi`'s walk reading a variable of its own file would
re-enter `get_or_init` on the cell being filled, which std's `OnceCell` answers with a panic (read in the code, not run). The way out: a
file's own code is a context (it is one today, `Entry::File`), and its variables are asked through the handle like a return value. That is
why §4 leaves `Ret` to the language: TypeScript's may be a function's value or a file's variables. Designed at TC6 step 6
([`10-tc6`](../03-typescript/12-context-layer/10-tc6-return-values.md) §5); the rule is this note's.

## 7. What a language does with it (TypeScript, for TC6 steps 3–6)

- `sem/flow.rs`: `Flow::returns`, the expressions of the def's own `return`s and of an expression-bodied arrow; `Expr::Call(site)`;
  `await e` read as `e`. A generator returns unknown, no `return` returns data, no body returns unknown.
- `eval.rs`: an `Expr::Call` arm next to `Expr::New`. `World` gains `returns(def, key)`; the walk wraps `&TypeScript` and the `ask` in a
  `World` (as `Quiet` wraps one today), and the test worlds answer unknown.
- `Ret`: a function's value for a def (`pending()` = `Value::data()`, `widest()` = `Value::wide()`); what it is for a file's code is step 6's.
- `Counts`: what `note_walk`, `emptied`, `replaced`, `handed` write today, and `first_walk` (§5.1).
- `relevance.rs`: `return` becomes a sink (TC3 step 6's note), or a parameter that is only returned stays unknown in every key.
- The targets of a site are resolved once per walk and kept, so `f()()` costs one resolution of each.
- With the layer off, TypeScript never calls `ask`: its graphs must not move.

## 8. Proofs of step 2 (core)

| | |
|---|---|
| a toy language with return values (`analyzer-core` tests) | the handle memoizes; a callee asked for mid-walk is walked once; rings of 2, 3 and 9 functions give the same values from every entry; nothing of a group is in the memo before it is final; a value walk counts toward `max_contexts` and not the budget; a cut callee marks its asker, and is asked again without a walk; the nesting cap cuts; the round cap marks `MaxRounds` and counts |
| **a toy where what is asked depends on a value** | a body line "call what `h` returns", so a member asks a new context in a later round: a join (4a) and a merge (4b) each have a test of their own |
| **every small program against a reference** | programs of up to 4 functions over the toy's lines, every one if the count allows, else a fixed seeded sample of at least 10,000 (no crate: core has no `proptest`); every context's value and sites, entered from every function, equal those of a reference of ~15 lines: start every value empty and walk everything again until nothing changes |
| counts once | a toy that counts per walk: a group walked in 3 rounds counts once per member; a parked walk that merged counts nothing |
| flat languages unchanged | every test of core, testkit, Rust, Bend and TypeScript green, and the snapshot files byte-identical (TypeScript with the layer on and off) |

## 9. Not in this note

- **Bend** keeps its worklist. Moving it onto the handle would bring its value walks under the limits (§2's gap), and is a Bend change of
  its own, if the owner wants it. Bend's stale reference to `eval::MAX_ROUNDS` (`calls.rs` `RETURN_IN_CYCLE`; the constant is `MAX_EVALS`)
  is noted here, not fixed.
- **Python** keeps its solver (it does not implement `Lang`).
- **Rust's RC4** uses the same handle; its `Ret` and `Counts` are its own.
- A memo that outlives a request ([`03-design.md`](../03-typescript/12-context-layer/03-design.md) §15.1): TC6 step 9 measures one "expand
  this node" request and says whether it is needed.

## 10. For the owner

1. (b), the solver answers, as §4: **yes / no**.
2. `walk(&self, …, ask: &dyn Ask<Self>, …)` for every language; `Summary` with `returns`, `counts` and `cut: Option<Cut>` in place of
   `complete: bool`; counts added once per final summary (§5.1): **yes / no**.
3. A value walk counts toward the cost limits and not the budget; a cut context is kept for the rest of the request (§6): **yes / no**.
4. `max_nesting` 64 as the first value, cut past it, measured in step 5: **yes / another number**.
5. Bend stays as it is in TC6 (§9): **yes / move it too**.

## 11. As built (step 2, 2026-12-11)

`ae84351` (2a, the shape) and `350a436` (2b, the handle), reviewed by the supervisor the same day: accepted.

- **2a**: `Lang`, `Ask`, `Summary { sites, returns, counts, cut }` as §4; every language `Ret = ()`, `Counts = ()`. Eight golden files
  take `value_walks: 0` (a `Debug` print of `Stats`; serialized output unchanged): the two `straight-line.graph.stdout` (1 line each) and
  TypeScript's six `context/*-off.txt` (one-line prints; each equal to the old file once the inserted text is removed, `cmp`).
- **2b**: `core/analyzer-core/src/solve/engine.rs` (647 lines with comments), tests `solve/value_tests.rs` (541). The memo is a
  `RefCell` never borrowed across a walk; `St` (frames, slots, parked members, cuts of this call, contexts read) is the handle's. Members are
  walked in slot order (the order met). The BFS clears the slot table between its steps (every slot is final there, debug-asserted).
- Proofs: core 181 + testkit 23, Rust 257 (14 ignored), Bend 209, TypeScript 706 (13 ignored); no snapshot moved in 2b. The reference
  test: 20,000 seeded programs, 150,440 contexts, equal, 1.4 s. The four mutations fail named tests; (c)'s test was too weak at first
  (nothing was walked after the early insert) and now also requires that the group ran rounds.

Readings the coder made, accepted as rules:

| | |
|---|---|
| the toy's join line | "call what `g` returns" cannot make a join (it asks `g`, not the functions in its value): the toy has `Each(g)`, ask `g` then each function in its value. The reference uses it too |
| a cut stops the rounds | a group stops its rounds at the first cut a round reads and settles cut (Python runs on to its fixpoint). Every member is cut either way (§6), so the values a further round would give are never read |
| a cut in this call | the context keeps its cut summary in the memo for the call; the next call walks it again. A cut summary counts once in a call, where its context is drawn (§5.1, since step 9b); drawn again in a later call, it counts again |
| rounds | 32 rounds after the first walk: a group that never settles is walked 33 times |
| nesting in rounds | a round's walks run at the head's depth + 1, which the head passed, so `max_nesting` is not looked at again for them; `max_contexts` and the cancel are, before every round walk |

### 11.1 Step 4 (TypeScript reads values), 2026-12-12

`b5c14c9` (4a, fixtures) and `2f6cfa5` (4b, the value), reviewed: accepted, with 4c to close (CLI tests, `bind-own-method`'s on half, the
relevance sink, `needs` reading returns). Found while building:

- **Rule 6 does not hold in TypeScript yet.** "Nothing yet" (`pending()`) and data are the same `Value::data()`, and a member of data is
  unknown by design (a string's `trim` is a function); so are `Omit` and a field read of data. A member of "nothing yet" must be "nothing
  yet", or an early unknown sticks (§5 rule 6, the Rust note of §5). **Step 5 adds a distinct "nothing yet" value** to TypeScript's
  `Value`: the bottom of every join, and every `eval` arm of it answers it. Until then, a cycle read through a member is less precise, and
  still the same from every entry (the rounds start every member at the same value).
- Resolving a site from inside `eval::solve` re-entered `env.vars.get_or_init` (the panic §6.1 predicted for module values, met inside one
  body): `Env` keeps the value being solved, and a read from inside the solve sees the round's value.
- A walk with the layer on walks a callee for its value before the BFS reaches it: `summaries reused` rises (tour `main`: 14 walks, 0
  reused → 15 walks, 2 reused, 2 value walks).
- `Caps::RETURNS` gates the whole of it: with the bit off nothing moves (the keyed bit-off files did not change).

### 11.2 Step 5 (cycles in TypeScript) and the nesting measure, 2026-12-12

`ae46bdf` (5a, fixtures; committed with one test red, fixed in 5b), `de184e8` (5b, "nothing yet" is its own `Value`: rule 6 holds in
every `eval` arm; a final "nothing yet" becomes data in one place, `Walking::returns`; keys cannot tell it from data), `a9f0fbc` (a
`SolveReport` in core, `Solver::report()`, read by the sweep; not in `Stats`). `return-recursive`, `return-cycle` (the same from both
entries, digests included) and `return-recursive-member` match their rows. Core and Bend green after `a9f0fbc`; Rust and Python not run
(an added public type and method; CI runs them).

The measure (dev profile, every call on a 32 MiB thread through `RUST_MIN_STACK`, layer on, every def, depth 1; nothing aborted):

| | tsc `src/compiler` | vscode `vs/base` | vscode `vs/editor/common` | vscode all `src` |
|---|---|---|---|---|
| defs | 12,219 | 9,713 | 5,654 | 207,648 |
| wall time, all graphs | 74.4 s | 1.65 s | 0.91 s | 85.1 s |
| deepest value-walk stack | 64 (the cap) | 11 | 11 | 22 |
| contexts cut `MaxNesting` | **53,722** | 0 | 0 | 0 |
| entries with that cut | **1,125** | 0 | 0 | 0 |
| groups | 17,548 | 177 | 68 | 15,515 |
| largest group | **620** | 6 | 2 | 6 |
| most rounds, one group | 8 | 32 | 2 | 32 |
| groups at the 32-round cap | 0 | 1 | 0 | **6** |

What it says, and what is not known yet:

- **The compiler's checker is one deep web of return values.** Every entry the cap cut is in `checker.ts` (`createTypeChecker` and its
  locals: `getTypeOfSymbolAtLocation`, `getPropertyOfType`, `getIndexType`, `getTypeFromTypeNode`, …). 1,125 of 12,219 entries now carry
  a cut that TC5 did not have. The stack is not the problem (64 deep fits in 32 MiB); the depth and the size of the groups are.
- **Not known:** the cost against TC5 on the same build (no "before" was run), what a deeper cap costs and cuts, and which reads ask
  (a site's callee, an argument, a hand-over, a returned value, a variable). These decide between: raising the cap; asking only where a
  call's value can reach an edge; a value walk that reads only the returns (not the sites), against §3's "one walk"; or keeping the cut.
- **Six groups on vscode did not settle in 32 rounds.** Values are finite (at most 8, nested at most 2, `Wide` absorbs), so a group that
  keeps changing for 32 rounds is suspect: a value or a site that differs each round without growing (a fresh object id per round, a key
  interned anew) would do it. Not looked at yet.
- `eval::solve` still starts a body's variable rows at data, not "nothing yet": rule 6 inside one body is not kept yet.

### 11.3 Step 5c: the cost of TC6, measured (2026-12-12)

`a469ca2` (5c: a body's variable rows start at "nothing yet"; no snapshot moved, one unit test now ends closed), `183f3fc` (probes behind
`__testing` and env: `SOLVE_PROBE`, `TS_PROBE_NO_RETURNS`, `TS_SWEEP_MAX_NESTING`, the asks table). Dev profile, 32 MiB thread, layer on,
every def, depth 1.

| | tsc, returns off | tsc, on (cap 64) | vscode all, off | vscode all, on |
|---|---|---|---|---|
| wall (2nd run) | 2.9 s | 93 s | 96 s | 137 s |
| walks | 12,214 | 2,396,224 | 205,885 | 741,927 |
| contexts | 47,399 | 47,492 | 593,850 | 603,151 |
| value walks | 0 | 2,384,010 | 0 | 536,042 |

Caps on tsc: the real depth is **124**; at 128, 256 and 1,024 nothing is cut, the largest group is 704, value walks about double (4.67 M),
wall 133–146 s, no abort on 32 MiB. **The cap is not the cost.**

What asks (asks that walked; "callable" = the final value holds a function, class, object or instance, a generous test):

| read that asked | tsc callable | tsc data / unknown | vscode callable | vscode data / unknown |
|---|---|---|---|---|
| a site's callee | 3 | 6,347 | 8,435 | 24,883 |
| an argument bound into a key | 8,455 | 154,833 | 46,921 | 43,999 |
| a returned expression (the asker is a value walk) | 31,351 | 583,797 | 54,509 | 96,340 |
| a variable row | 49,078 | 759,620 | 97,476 | 135,461 |

- **About 92% of the compiler's asks end as data or unknown**, and variable rows and returned expressions are 85% of them. A body's
  rows are solved all at once (`eval::solve`), so every `const t = getTypeOfSymbol(s)` asks, whether or not `t` reaches an edge.
- The groups are the checker's: `getFlowTypeOfReference` heads 620 members, 59 of them callable; 1,142 of 17,548 groups have 100 or more.
- **The six capped groups on vscode are one function**, `transformErrorForSerialization` (`vs/base/common/errors.ts`), which returns an
  object holding its own call's result (`cause: cause ? transformErrorForSerialization(cause) : undefined`). From round 4 its value
  alternates between two objects and never settles: an object cut at the depth limit is written in a bare form that is not a growth,
  and a round's value is not joined with the last. Cause read, not confirmed.
- Hand-overs never ask.

The owner kept this cost in TC6 (D92). What is computed for nothing, measured one request at a time, and the ways out for a later step in
every language: [`10-the-cost-of-values.md`](10-the-cost-of-values.md).

### 11.4 Step 5 closed: the cap and a value that only grows (2026-12-12)

`336bc6d` (`Limits::max_nesting` defaults to 256, D92) and `2f7dd04` (`Lang::grow`, row `return-self-object`). Accepted.

- **Cause confirmed** (on the fixture, with `SOLVE_PROBE`): `wrap` returned object 3 = `{cause: undefined | object 2, run}` in round 3;
  round 4 would nest object 3 three deep, past `MAX_DEPTH` 2, and the depth cut (`nested.rs` `normal_value`, the too-deep object becomes
  an open member) gave object 2 again: 3 → 2 → 3 until round 32.
- **The fix is in core's shape**: `Lang::grow(last, next) -> Ret`, called by the engine after each member's walk in a round, default
  `next` (no other language changes); TypeScript joins the two. The language could not do it alone: the previous round's value is the
  engine's, and a walk never sees it. **§4's `Lang` gains this method; §5 rule 4 reads "a member's value is `grow(last, next)`"**, which is
  what makes the Rust note's "boxes only gain" hold for a language whose cut is not a growth.
- `return-self-object` settles (`call work`, no `max_rounds`); undoing the fix fails it alone. vscode `vs/base` again (release, probe,
  depth 1,000): 977 groups, the largest 6, **0 at the round cap, at most 3 rounds**, 0 cut by the 256 cap.
- The fixture and the fix went in as one commit, not fixture first; accepted (the mutation shows the row guards the fix).

### 11.5 Step 6: a module's values come from its file's context (2026-12-12)

`999c8e6` (6a, fixture `module-import-cycle`) and `1075adf` (6b). Accepted; the measure waits for disk.

- TypeScript's `Ret` is `enum Ret { Func(Value), File(Arc<[Value]>) }`: one type, because the solver has one `Ret` per language and a
  file's code is already a `Func` with no outline index. `File` holds one value per row of the file code's `Flow::vars`. `pending()` and
  `widest()` are `Func(nothing yet)` and `Func(wide)`; a `Func` read as a file is "this value in every row", so a file not yet worked out
  is nothing yet in every row and a cut file is unknown in every row. `grow` joins row by row.
- With `Caps::RETURNS` on, `module_value` asks `returns(file, open key)` and takes the row; no `Env` of a file is kept across walks
  (`TypeScript::modules` only with the bit off), which is 09 §6.1's rule. `World::files_read_files()` (default false; true only in a walk
  with `RETURNS`) lifts `module_reads_module`: an import cycle is a group.
- `module-call-initializer`, `module-reads-module` and `module-import-cycle` flipped as their rows say; nothing else moved.
  `module-import-cycle` is the same from both entries (contexts, digests, edges, and each file's `Ret::File`).
- A callee only a module row calls (`make`) and a file's code are walked for a value and not drawn; the "walked alone" test now compares
  drawn contexts only.
- Mutation (b), `pending()` unknown, is caught by the row snapshots and the walked-alone test, not by the two-entry test: the wrong answer
  is the same from both entries. The rows are the guard.

**The measure of step 6** (dev profile, 32 MiB, layer on, depth 1; no abort, no `MaxNesting` cut, no group at the round cap):

| | tsc `src/compiler` | vscode all `src` |
|---|---|---|
| wall | 193 s (5c: 93 s; returns off: 2.9 s) | **907 s** (5c: 137 s; returns off: 96 s) |
| walks / value walks | 4.93 M / 4.91 M | 6.76 M / 6.55 M |
| groups / largest / most rounds | 22,889 / 704 / 8 | 159,657 / **271** (5c: 6) / 4 |

tsc's doubling is the cap of 256 (5c measured 4.67 M value walks at 128 and more). **vscode's ~9× over returns-off is outside what D92
accepted (~1.4×)** and is new with step 6. Supposed, not checked: a module variable asks its file's context, that file's rows read other
files' variables, and one request walks much of the import graph, for every entry. Step 6c isolates it before the owner decides.

### 11.6 Step 6c: where step 6's cost is (2026-12-12)

Probes only, not committed (uncommitted edits in six files): `TS_PROBE_NO_FILE_READS` (`files_read_files()` false),
`TS_PROBE_NO_FILE_CONTEXT` (5d's module path: the kept `modules` env, calls in module rows unknown, `RETURNS` on), and four counters in
core's `SolveReport` through a new `Lang::probe_is_file` (TypeScript: a def with no outline index). **The counters run in every build,
not behind `__testing`, and scan the solver stack on every value walk: they must not be committed in that form.** Dev profile, 32 MiB,
layer on, depth 1, one run at a time; vscode all `src` (207,648 entries, 819,179 sites), tsc `src/compiler` (55,470 sites).

| | wall | walks | value walks | file walks | value walks under a file | groups | with a file (largest) | largest |
|---|---|---|---|---|---|---|---|---|
| vscode (a) as built | 946 s | 6,756,078 | 6,550,193 | 956,916 | 5,819,656 | 159,657 | 17,751 (271) | 271 |
| vscode (b) no file reads | 865 s | 6,239,035 | 6,033,150 | 615,089 | 5,293,482 | 156,504 | 15,800 (271) | 271 |
| vscode (c) no file context | 82 s | 741,747 | 535,862 | 0 | 0 | 15,515 | 0 | 6 |
| tsc (a) | 177 s | 4,925,950 | 4,913,736 | 27,721 | 237,777 | 22,889 | 4,257 (12) | 704 |
| tsc (b) | 173 s | 4,903,811 | 4,891,597 | 23,413 | 214,924 | 21,544 | 2,912 (12) | 704 |
| tsc (c) | 126 s | 4,679,682 | 4,667,468 | 0 | 0 | 18,632 | 0 | 704 |

- (c) gives 5d's walks back (741,747 against 741,927) and its largest group (6); (a) gives step 6's. (c)'s 0 file walks confirm the
  file test. **Walls are noisy** (vscode (c) 82 s against 5c's 137 s and returns-off's 96 s, the same walks): compare walks.
- **The guess of §11.5 is wrong in its cause.** Reads between files are 8% of vscode's wall and 0.5 M of 6.76 M walks. The cost is a file's
  context being asked at all: 89% of vscode's value walks run with a file context on the stack, about 4.6 file walks per entry and 6 value
  walks under each. Supposed, not checked: this is the cost note's I1 and I2 ([`10`](10-the-cost-of-values.md) §3) applied to a file:
  reading one module variable walks the whole file's code (every top-level site, every row, every argument bound into a key), and a
  file's functions that read its variables make one group with it (groups with a file reach 271 members even in (b), with no reads
  between files). (b) against (c) mixes asking the file and evaluating its rows' calls; they were not separated.
- tsc: most of its cost is there without the file context ((c) 126 s; returns off 2.9 s; that is the cap of 256, D92). The file context
  adds 41%.
- The five vscode entries with the most file walks tie at 187 (`chatListRenderer.test.ts`, 217–458 ms each); the run averages 4.5 ms per
  entry in (a) and 0.4 ms in (c). The spread per entry (median, 95th, largest) was not printed.

What each choice changes, edges by site (paired by position and the passed flag):

| | sites gaining | losing | changing | edges gained | edges lost |
|---|---|---|---|---|---|
| vscode (a) vs (c) | 4,056 | 25 | 986 | def 4,908; value_type_mismatch 488; anonymous_function_called 199; function_typed_value 13 | function_typed_value 759; def 328; anonymous_function_called 4; any_or_untyped 3 |
| vscode (b) vs (c) | 4,064 | 25 | 986 | the same, def 4,916 | the same |
| vscode (a) vs (b) | 0 | 8 | 0 | none | 8 def |
| tsc (a) vs (c) | 188 | 0 | 14 | anonymous_function_called 195; def 7 | function_typed_value 14 |
| tsc (b) vs (c) | the same as (a) vs (c) | | | | |

- The file context buys about 5,000 of vscode's 819,179 sites (0.6%) for about 9× its walks; reads between files buy nothing (−8 defs,
  not explained: (a) reads more and draws fewer).
- Not checked: whether the 328 lost defs and the 488 new `value_type_mismatch` are right. The dumps were deleted.

**Decided (D93, 2026-12-22): off until the cache.** See §11.7.

### 11.7 Step 6 postponed: the file's context behind its own bit (D93, 2026-12-22)

**Built: step 6d, `23b33898`, accepted 2026-12-22.** One test decides, `TypeScript::asks_files` (`RETURNS` and `FILES`); `module_value`,
`files_read_files` and `file_rows` ask it. `core/` did not change; the 6c probes are gone from the tree.

- A new bit `Caps::FILES`, not in `Caps::BUILT`. With it on (and `RETURNS`), step 6 as §11.5 describes it. With it off, the path of
  step 5: a module variable is read from the env the language keeps for the request (`TypeScript::modules`), evaluated by the language
  itself, whose `returns` answers unknown. So §6.1's rule holds with the bit off too: nothing kept depends on an `ask` answer.
- What is lost until then: `const handler = make()` at the top of a file is unknown again, and one module's value does not read another's
  (`module_reads_module` is counted again). Run (c) of §11.6 is the forecast: 741,747 walks on vscode, largest group 6.
- **When it comes back**: with the memo that outlives a request ([`10`](10-the-cost-of-values.md) §4 B). A file's context has one key, the
  open one, so a session that keeps summaries would walk each file once and not once per entry. Two limits of that, supposed and not
  measured: a cache does nothing for the first request of a session, and a file inside a large group is still worked out with the whole
  group the first time. Those are what §4 A of that note is for (a value computed only when something reads it).

As built:

- The three rows' snapshots are byte for byte those before `1075adf`; no other snapshot moved. `snapshots/context/files-on.txt` (four
  entries, `BUILT | FILES`) was blessed on step 6 as it was, before the bit existed, and keeps that code tested. The import-cycle test
  and the walked-alone test run with the bit on too.
- `module_reads_module` is 1 again under `BUILT` on `module-reads-module` and on both entries of `module-import-cycle`; with the bit on, never.
- **The walks are run (c)'s exactly**: vscode all `src` 741,747 (value walks 535,862; 15,515 groups, the largest 6), tsc `src/compiler` 4,679,682
  (4,667,468; 18,632, the largest 704); no group at the round cap, no `max_nesting` cut. Its wall times were taken on a loaded machine and say nothing.
- `TS_PROBE_FILES=1` turns the bit on in a `__testing` build, for the measure when it comes back.
- 727 passed, 13 ignored. Of the mutations, "always ask the file" leaves `module-call-initializer` green: with the bit off a file answers
  unknown, which is that row's answer. The two other rows and ten other tests catch it.

### 11.8 Step 9b: a context is counted where it is drawn (2026-12-22)

**Built: `9a85a314`, accepted 2026-12-22.** `graph_within` calls `Lang::count` beside `stats.cut`, once per context it draws; `finalize` counts nothing.
No snapshot moved.

- `Solver::summary` draws nothing, so it counts nothing. Only tests call it, and none reads a count after it.
- A second `graph_within` on one solver counts a context again when it draws it from the memo, as it does its cuts. TypeScript makes a solver per
  request, so this does not show there.
- The whole request was wrong too, by less: `createProgram` reported 7,408 origins for 7,312 edges, now 7,312.
- Two core programs (the join and the merge) gained `Call` lines, so that every member is drawn and the count of 3 still says "once per member".
- Tests: `a_context_is_counted_where_it_is_drawn_and_not_where_it_is_only_asked` (core),
  `the_origins_add_up_to_the_total_on_every_entry_at_every_depth` (every context row at depth 1, 2 and whole) and
  `a_body_walked_only_for_its_value_counts_no_origin` with the fixture `counted-when-drawn`. The last one exists because no row of the context
  table has an unresolved call in a body read only for its value: with `count` back in `finalize`, the test over the table stays green.
- 729 passed, 13 ignored (TypeScript); core 205, Bend 209, Rust 257. Python: CI.
