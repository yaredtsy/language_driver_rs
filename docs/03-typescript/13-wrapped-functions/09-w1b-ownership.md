# 03.13.9 Step W1b: who owns the calls

```
W1b  (typescript-analysis)
├── 1. what happens by itself once W1 is in ──── and why that alone loses calls
├── 2. the three changes
│     ├── a wrapped def is handed over where it is written
│     ├── a name that holds a wrapped def hands it over
│     └── what does NOT change (calling the name)
├── 3. the rows of policy.md ─────────────────── written before the code
├── 4. the proof ─────────────────────────────── five checks
├── 5. the measure ───────────────────────────── cost, before and after
├── 6. the tag
├── 7. stop and ask
└── 8. the order of the commits ──────────────── so that every commit is green
```

## 1. What happens by itself once W1 is in

The analysis crate does not decide what a def is. It takes the outline of `typescript-syntax` and finds each def's node in the
program's tree by its span (`sem/mod.rs`, `FileDefs`, the map `def_of`). An arrow and a function expression are already node kinds
that can be a def (`can_be_a_def`). So with W1 in, and no line changed here:

| | Before W1 | After W1 alone |
|---|---|---|
| the function inside `const record = wrap(function* () { send(); })` | part of the def around it | a def: `calls --entry record` works |
| `send()` | a site of the def around it (or of the file) | a site of `record` |
| the walk of the def around it (`Collector::collect`, `sem/collect.rs`) | goes into the function | **stops at it**, as at any nested def |
| does anything lead from the def around it to `record`? | not needed | **no** |

The last row is the problem. `record` is in no tree unless it is asked for by name. "Never fewer calls in the tree" is broken until an
edge leads to it. That edge is the whole of W1b.

## 2. The three changes

### 2.1 A wrapped def is handed over where it is written

`Collector::collect` records each nested def it stops at, with one flag: is it handed over by its own place? Today the flag is true for
one case, a named function expression written as an argument (`xs.map(function step() {})`, `is_handed_function_expression`,
`sem/handed.rs`). **A wrapped def is the second case**: it is written as an argument of a call, by definition.

- How the analysis knows a def is wrapped: the outline says so (`Def.wrappers` is not empty). **It never reads the shape again**: the
  rule of what is wrapped has one copy, in `typescript-syntax`.
- What it gives: a passed edge (`Edge.passed`, D22) from the def around it, at the function's place, to the wrapped def. The node is
  drawn `[Passed]`. With the context layer on, the hand-over carries what the function captures, as any handed-over def does since TC3
  (row `capture-handler`).

```
src/store.ts                         (the file's own code, D32)
├── loadId [Passed]                  const loadId = gen(function* () { … })
│   ├── readFile
│   └── hash
└── make [Passed]                    const make = gen(function* () { … })
    ├── send [Passed]
    │   └── hash
    └── record [Passed]
        └── send
```

### 2.2 A name that holds a wrapped def hands it over

`register(make)`, `{ record, flush }`, `return record`: a name in a hand-over position. The analysis asks the checker for the name's
declaration and then what that declaration is as something to enter (`callable_declarations`, `sem/hierarchy.rs`). For a variable it
answers "the arrow or function the variable holds", and for `const make = gen(…)` the variable holds a **call**, so today the answer is
nothing.

New: for a variable, a class property or a `const` literal's property whose value is a call, the answer is **the wrapped def the
outline put on that holder**, when there is one. Used on the hand-over path only: in `Sem::handed_over`'s loop over the names of a
body, beside the arm for a name that holds an object literal (the same kind of hand-over-only rule), and **not** in
`functions_of_declaration`. **Corrected 2026-12-04** (the coder's stop at W1 commit 3): this file said `functions_of_declaration`, but
that function is also how the context layer values a name (`sem/flow.rs` `expr_of` → `functions_named`, so a call `record()` would get
the def as its callee) and how it reads a field (`field.rs`); the answer must reach neither. The counts that also go through it (a
`bind`, a `call` / `apply`, an element access with a literal key) do not see a wrapped def either, which is right: `make.bind(x)`
binds what the wrapper returned, not the def.

### 2.3 What does not change: calling the name

`record("x")` stays what it is today: an `External` named after the call that made the function (D56), or `function_typed_value` for
`<Fwd />`. The callee path must **not** use 2.2's answer. Whether a call of the name reaches the def is W2, and it needs the evidence
of spike A. A row pins today's answer so that W2 moves it on purpose.

> Why a hand-over may reach the def and a call may not: a hand-over says "this value is given to something", which is true whatever
> the wrapper did with the function. A call says "this function runs now", and `lazy(() => import(…))` shows that is not always so.

### 2.4 Places to read, not to change blindly

Every place that asks "is this node an anonymous function" must already ask `def_of` first, because D21 made some arrows defs. The
coder lists the places and says for each whether it does: the table's value for a function written in place (`sem/flow.rs`, where
`def_of` is asked before `anon_at`), `anonymous_function_called`, the key's `AnonAny`.

## 3. The rows of `policy.md`

Written into `languages/typescript/docs/policy.md` by the reviewer **before** the coder starts, with the expected tree of each written
by hand. A snapshot that differs from the hand-written tree is discussed, not blessed.

| Row | What it pins | Fixture (new, under `tests/fixtures/wrapped/`) |
|---|---|---|
| `anonymous` (amended) | "their calls belong to the enclosing def", **except** a function the outline names through a call: row `wrapped` | |
| `wrapped` | the calls of a wrapped function are its own; it is drawn `[Passed]` under the def it is written in; at the top of a file, under the file's own code | `src/store.ts`: `setup`, `setup.<locals>.record` (the file entry: `tests/file_entry.rs`) |
| `wrapped-nested` | a wrapped def inside a wrapped def inside a declared function: three levels of `[Passed]`; each def is an entry of its own | `src/nested.ts` |
| `wrapped-by-name` | `register(make)`, `{ record, flush }` handed to a library, `return record`: a passed edge to the wrapped def at each name | `src/by_name.ts` |
| `wrapped-call` | `record("x")`: the `External` library-made function, as before W1 (W2 will change this row) | `src/call.ts` |
| `wrapped-jsx` | `<Fwd />` with `const Fwd = forwardRef(…)`: what it was before W1. **Corrected 2026-12-04** (run with `cli-c-close` on the fixture): with `forwardRef` from a package that is `External` `forwardRef()`, counted `library_made_function` (row `library-made`, D56), not `function_typed_value`. `Fwd` is `[Passed]` under the def it is written in | `src/fwd.tsx` |
| `wrapped-project-wrapper` (context) | `const GET = withAuth(async (req) => { audit(req); })` with `withAuth` written in the project and calling its parameter. With the layer on, the call inside `withAuth` reaches `GET` in the context where it was handed over (TC2's mechanism, now with a def where an anonymous arrow was). A context row: the policy table runs the engine alone | `fixtures/context/wrapped-project-wrapper` |
| `wrapped-capture` (context) | `make` binds `client`, and `record` inside it calls `client.send()`: handed over with what it captures | `fixtures/context/wrapped-capture` |
| `wrapped-class-property` | `handle = wrap(() => { … })` in a class: a Method def that nothing hands over, as an arrow field (D81, settled with the first run 2026-12-04): `new Panel()` draws the constructor and counts the initializer's own sites (`wrap()` = 1); `save()` is `Panel.handle`'s own | `src/in_class.ts` |

## 4. The proof

1. **All tests.** `cargo test` in `languages/typescript` (with `-j2`, `--test-threads=2`): green, with the count of tests before and
   after. The coverage scan (`sem/coverage.rs`) reads "missed 0". It scans every project under `tests/fixtures`, so the new project is
   its fixture (no coverage fixture file is added; measured in W1 4b: `engine/14-wrapped.md`).
2. **Every wrapped def is led to.** A new test over every fixture: for each def whose `wrappers` is not empty, the graph of the body it
   is written in (the def around it, or the file) has a passed edge to it. This is the check the coverage scan cannot make: the scan
   takes every def as an entry, so a def nothing leads to still has its calls drawn. A wrapped def written in a class body (a field)
   is listed apart with a count and not asserted: nothing leads to it, as nothing leads to an arrow field (D81).
3. **No call lost on real code.** `measure_coverage` (the ignored test, `TS_MEASURE_ROOT` / `TS_MEASURE_FILE`) on the V-NOC frontend,
   the Effect probe and the compiler: the number of call-like nodes scanned is the same before and after, and the misses are 0 both
   times. The reviewer runs V-NOC.
4. **Only the owner moved.** The sweep's site dump (`TS_SWEEP_SITES`, `tests/sweep.rs`; `[check: what it writes is enough to compare]`) before and after, on the Effect probe and the V-NOC frontend:
   every site of the old dump is in the new one with the same target; what differs is the def it belongs to, and the new passed
   edges. Any site whose **target** changed is listed and explained.
5. **The golden entries, read by hand.** V-NOC's `TaskDetailPanel`, `Dashboard`, `HomePage`, and the samples of the context layer:
   the tree before and after, side by side. Expected: the calls inside `useCallback(…)` move one level down, under a `[Passed]` node
   with the handler's name, and a def renamed by D79 or D80 shows its new qualname (each one listed by `outline --renames`). Nothing else.

## 5. The measure

In `languages/typescript/engine/14-wrapped.md`. Release build, the CLI before (the last cost binary) and after.

| What | How |
|---|---|
| contexts and tables per request | `--timing` on each sample entry, whole and at `--depth 3` |
| time and peak memory, layer on and off | `scripts/ts-try.sh cost` on the V-NOC frontend, three rounds |
| the sweep | `scripts/ts-try.sh sweep` at depth 1 on the V-NOC frontend: counts by edge kind, `decl_not_in_outline` and `engine_kind_unhandled` must stay 0 |
| T3 Code, with its dependencies installed | once, if the disk allows (about 3 GB): the sweep at depth 1 on `apps/server`. It is the first run of the analyzer on the codebase this folder is about. If it does not fit, say so in the tag notes |

More defs means more tables. There is no line to pass (D62: the cost is measured, not gated), and the number goes in the tag notes.

## 6. The tag

`typescript-v0.5.0`, a minor step: `policy.md` rows changed, and the default trees of files with wrapped functions change shape.
The notes say: what is a def now, with the three examples; that existing qualnames changed only by D79 / D80 (proof 3 of W1: the renames and the defs whose occurrence
moved, counted per codebase in `engine/14-wrapped.md`); that calling a wrapped name is still a library leaf (W2); the cost numbers; that functions held by a property of a returned
literal are not named yet ([07](07-w0-measure-and-spikes.md) §2.1). Then the driver in `vnoc` is re-pinned and the film resumes.

## 7. Stop and ask

- A site's target changes in proof 4.
- The walk reaches a wrapped def twice in one body (once by its place, once by its name in the same statement) and draws two edges
  where one is meant: say what the graph gives before choosing.
- `wrapped-class-property`: the construction draws the def, or counts anything but the initializer's own sites (D81: nothing hands it
  over, as an arrow field).
- A golden entry changes in any way other than calls moving under a `[Passed]` node and the renames `outline --renames` lists.
- The cost on the V-NOC frontend rises by more than a quarter.

## 8. The order of the commits

W1 switches the rule on, and the analysis must be ready when it does. So the analysis side is built **first**, while no def has a
wrapper yet and nothing can move:

| # | Commit | Crate | What moves |
|---|---|---|---|
| 1 | the readers the rule needs in `sem.rs` ([08](08-w1-the-outline.md) §3, first row) | `typescript-syntax` | nothing: no caller yet |
| 2 | the field `wrappers` on `Def` ([08](08-w1-the-outline.md) §4) | `core` | nothing: empty everywhere, not serialized when empty. Every language's tests run |
| 3 | §2.1 and §2.2: the walk's flag and the by-name answer read `Def.wrappers` | `typescript-analysis` | nothing: no def has a wrapper. The code is not yet reached by a test, and the next commit is what tests it |
| 4a | the rule (08 §2, with D78, D79, D80), `former_names` and `outline --former` / `--renames`, the outline fixtures of 08 §5, and every existing snapshot the rule moves, each listed with its reason | `typescript-syntax`, `typescript-cli`, snapshots of `typescript-analysis` | the outline, and the existing trees of files with a wrapped function |
| 4b | the rows of §3 (written into `policy.md` by the reviewer just before), their fixture project `tests/fixtures/wrapped` and two context fixtures, their snapshots, the test of §4 proof 2, a file-entry test of a top-level wrapped def | `typescript-analysis` tests | the new rows |
| 5 | Python fills `wrappers` from decorators. **Not in `typescript-v0.5.0`** (D89): a later Python release | `python-syntax` | Python's outline snapshots gain the field; no name moves |

Commit 4 is two commits (split 2026-12-04, before its prompt): one sitting could not hold the rule, the former names, every moved snapshot and nine new rows, and the renames on real code (proof 3 of 08) are reviewed before new rows are blessed. 4a keeps every test green by blessing the existing snapshots the rule moves; the new rows of `policy.md` name fixtures that 4b adds, so they go into `policy.md` just before 4b. After 4b the reviewer removes one guard of commit 3 at a time and sees a row fail, since commit 3 had no test of its own.

Back: [the folder's README](README.md)
