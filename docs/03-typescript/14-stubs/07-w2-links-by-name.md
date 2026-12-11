# 03.14.7 Step W2: links by name

```
W2  (the first step that changes a graph)
├── 1. what the user sees
├── 2. the rule
├── 3. where it goes in the code ──── the resolver, for every precision; the layer's value of the name; the stubs in Sem
├── 4. the tripwire and a wrapped def
├── 5. policy rows and fixtures
├── 6. proofs and the measure
└── 7. steps
```

This is step W2 of the wrapped-functions plan ([`13-wrapped-functions/06`](../13-wrapped-functions/06-recommendation.md) §3), which had
no working file. It is written here because its evidence is a **row**: derived from the wrapper's types, or written in a stub.

**Depends on:** W1 tagged (`typescript-v0.5.0`), S2, and the owner's answer to **Q-WF5** (may a call of a wrapped name reach the wrapped
def). **Does not need TC6.**

**Re-read against the code at `4260788` (2026-12-10, step 0).** All three are met: `typescript-v0.5.0` is tagged, S2 is closed, Q-WF5 =
**D84** (yes), and Q-WF9 = **D88** (yes), so §2.2's nested case is designed below. The re-read changed five things, each marked *(step 0)*
where it stands: what the rule walks (§2.2), the resolver's place (§3a), the layer's place and what it must not touch (§3b), how the stubs
reach the resolver (§3c), and what the tripwire can and cannot catch (§4). The rows of §5 lost one, renamed one and gained two.

## 1. What the user sees

```ts
const record = Effect.fn("record")(function* (e: string) { yield* send(e); });
const onSave = useCallback(() => { save(); }, []);
const Row    = memo((props: Props) => { … });
```

| Code | Today (W1) | W2 |
|---|---|---|
| `record("x")` | a library leaf, `Effect.fn()()` | the def `record` (class 2, derived) |
| `onSave()` | unresolved, `function_typed_value` | the def `onSave` (class 1, derived) |
| `<Row />` | unresolved, `function_typed_value` | the def `Row` (a shipped row: `memo` returns its argument) |
| `const sorted = useMemo(() => sort(xs), [xs]); sorted.map(…)` | as it is | **unchanged**: `sorted` holds data, not the function (class R is about the value: S3) |
| `const Page = lazy(() => import("./Page")); <Page />` | unresolved | **unchanged** (class 3, no row: C23) |

On the film's path (`start → onTurn → record → send → hash`) this gives `start → onTurn` and `record → send`. The step through the
service, `onTurn → record`, is S4.

## 2. The rule

> A call, a JSX element or a tagged template whose callee is **a name that holds a wrapped def** reaches that def, when the row of
> every wrapping call says the name is the function.

In full:

1. **The callee is a name of a holder.** The callee (an identifier, a JSX tag name, or a property access) has a symbol, and **every**
   declaration of that symbol is the holder of a def with wrappers; otherwise the rule does not apply (an answer is never part guessed).
   This is the lookup W1b built for hand-overs, `Sem::wrapped_def_of_declaration` (`sem/handed.rs`): a `VariableDeclaration`,
   `PropertyDeclaration` or `PropertyAssignment` of project code whose name is the `name_range` of a def with non-empty `wrappers`
   ([`13-wrapped-functions/09`](../13-wrapped-functions/09-w1b-ownership.md) §2.2). The outline's answer is used; the wrapping shape is
   not read a second time. A wrapped function that does nothing has no def (D78 filter (c)), so its holder answers nothing and its call
   stays as today. *(step 0)* **Not a `new`**: no row is about a construct (06 point 8).
2. **The name holds what the wrappers returned.** *(step 0, with D88)* The outline's shape (`typescript-syntax` `outline.rs` `read`) lets
   the call that carries the function sit anywhere on the spine: `wrap(f)(opts)` and `wrap(f).pipe(g)` are wrapped defs too, with
   `wrappers: wrap`, and their names hold what `(opts)` or `pipe` returned. So the rule walks **up from the def's function node to the
   holder**; it does not read the initializer again:
   - the function's parent is the call that carries it (its first argument, as the outline requires);
   - from each carrying call the next node up is either **a call whose first argument it is** (a wrapper inside a wrapper, D88: that call
     carries next) or **the holder's declaration**, whose initializer it is. Anything else (the callee of a further call, the object of a
     property access) means the name holds something no wrapper returned: the rule does not apply, and the site is counted
     **`wrapped_call_not_outermost`**;
   - the carrying calls met on the way are the wrappers, innermost first, as many as the def's `wrappers` (a debug assertion).

   `memo(forwardRef(f))` meets `forwardRef(f)`, then `memo(…)`. `Effect.fn("x")(f)` meets one call, `Effect.fn("x")(…)`, whose base has one
   `()` (`row_at` reads the row of `Effect.fn()`). `create<S>()(mw(inner(f)))` meets `inner(f)`, `mw(…)`, then `create<S>()(…)`.
3. **The row of every wrapper says so.** Each carrying call met in point 2 is asked `row_at` ([06](06-s2-finding-the-function.md));
   all must answer one of the first two lines:

| The row has | Means | The site |
|---|---|---|
| `flow: arg0 -> return` (class 1, or written) | the name **is** the function | reaches the def |
| `wraps: return wraps arg0` (class 2, or written) | calling the name calls the function with the same arguments | reaches the def |
| anything else, or no row | the name is something else | as today |

`create<S>()(…)` has no row and is class 3 by its types (its parameter and its result take different parameters), so a call of a store
stays a leaf although `mw` and `inner` are class 1: row `member-store` does not change.

Both kinds of row give the same edge: a plain call edge. Core stamps one basis per language (D70), so there is nothing to tell them
apart with, and no new mark. It is Python's rule for a decorated function whose decorator keeps the signature (`interp/bind.rs`,
`decorator_changes_signature`), with the row in the place of Python's list.

**What a row can do here that types cannot.** `memo(C)` and `forwardRef(f)` are class 3 by their types. The shipped rows of
[03](03-the-design.md) §2.4 (`stubs/react.toml`: `memo` `flow`, `forwardRef` `wraps`) say what they do, and `<Row />` reaches the
component. And the other way: a project that knows its `<T>(f: T): T` wrapper returns something else writes `flow = []`, and its calls
stay leaves.

## 3. Where it goes in the code

One function decides (a) and (b): **`Sem::wrapped_named(checker, name, style) -> Vec<Func>`**, the defs a name holds by §2 (empty when
the rule does not apply). It finds the name's symbol as `functions_named` does (`sem/handed.rs`: shorthand value symbol, alias followed),
asks `wrapped_def_of_declaration` of each declaration, and walks and asks the rows as §2.2 and §2.3 say. A second reading of the rule
is the bug to refuse in review.

**(a) The resolver, at every precision.** *(step 0, the `[check]` answered)* The name is lost early, not where 07 first said. In
`Sem::callee_found` (`sem/resolve.rs`) the callee's declarations come from `declarations_of`, the port of the engine's call hierarchy
(`sem/hierarchy.rs`). For `f` in `const f = id(() => {…}); f()` it follows the symbol to the `VariableDeclaration`, finds an initializer
that is not an assigned function, and answers **nothing**. Then `declarations_of_signature` asks the checker's signature, whose
declaration is the arrow inside `id(…)`, not a valid call-hierarchy declaration: nothing again (W0's finding). Then the site becomes
`Unknown(why_unknown)`, and `resolve` turns `FunctionTypedValue` into `LibraryMade` when D56's seven conditions hold (class 2: `record`),
or leaves it (class 1: condition 7, a returned type parameter).

So the rule is asked **right after `declarations_of` answers empty**, before the union symbol and the signature: there the callee node is
at hand. `wrapped_named(callee)` not empty → the answer is `Resolved::Def` of each, and nothing after it runs (so `library_made` is not
reached, and `library_made_function` falls). `declarations_of` and `declarations_of_signature` stay the port, unchanged. It is a fact about
a name, not a context, so it is the same with `--engine-only`. This changes the default graph: the tag notes say so.

**(b) The layer's value of the name.** *(step 0)* The layer reads a name's functions in two places, both through `functions_named`:
`expr_of` (`sem/flow.rs`, a name or access becomes `Expr::Def`, else a variable) and `pass_to` (`sem/flow.rs`, a name handed to a project
function's parameter). In both, where `functions_named` gives no function, `wrapped_named` is asked, and a def it gives is a function as
any (`Expr::Def`; a passed def). So `{ record }`, `use(record)` and `const r = record; r()` carry the def. S4 needs exactly this: the
object bound to a key has `record` as a member.

**Not inside `functions_of_declaration`**, which is what W1b refused (`sem/handed.rs`, its doc on `wrapped_def_of_declaration`) and still
holds: that function also feeds the uncovered counters (`bind`, `call`/`apply`, a literal element access: `Uncovered::*` in
`sem/handed.rs`), `holds_def` (does a type hold project functions), `uncovered.rs`'s `render` check and `field.rs`'s field reads. Putting
the rule there would move those counters, against proof 4.

*(step 2 decided, after 1b)* In `expr_of` the defs `wrapped_named` gives (when `functions_named` gives no function and no class) take the
place of `functions` **before** the code that follows, not as a return of their own: so an access that names exactly one of them is a field
read (`field_read`, D75) as for any function a class property holds, and `const f = this.load; f()` is carried. `field.rs`'s own
`functions_named` (what a constructor writes into a field) is not changed. The layer does not count `wrapped_call_not_outermost`: the
resolver counts the site once.

**The lookup gets a map.** `wrapped_def_of_declaration` finds the def by a scan of the file's defs for the name's span
(`FileDefs::wrapped_def_named_at`, `position`). Asked from `expr_of` that is once per name the layer reads, so `FileDefs` keeps the wrapped
defs by `name_range` (a `HashMap<Span, usize>` built with the outline, read by key only).

**(c) The stubs reach the resolver.** *(step 0)* `row_at` takes `&Stubs`, and today `Project` holds them beside `Sem`
(`lib.rs` `Project { sem, stubs }`); `Sem::matched` keeps the table built from the first stubs it is given and asserts the digest of every
later call. The resolver is `Sem`'s, so **`Sem` owns the stubs** (moved from `Project`, given at `Sem`'s build; `Project::stubs()` reads
them through), and `matched` loses its "another digest is a bug of the caller" case. D90 allows the move; nothing public changes.

**One answer per holder.** `row_at` is asked once per holder, not per site: `Sem` keeps each holder declaration's answer
(`RefCell<HashMap<P<Node>, …>>`, read by key only, never iterated: rule 9), as `bodies` is kept. The first wrapped name of a request
builds the stub table (`matched`); a request with none never does.

**Not touched:** the outline (no name changes, rule 1 of [01](01-the-idea.md) §4); the hand-over rule of W1b (a name handed over is
drawn whatever its row); `callable_declarations` and `declarations_of` for callee resolution in general.

## 4. The tripwire and a wrapped def

The tripwire asks: does the function the layer draws fit the type the engine gives the site? For a wrapped def the question must be
asked of the **holder's** type. `record` is drawn at `analytics.record("x")`, where the engine's type is the service's
`(event: string) => Effect<boolean>`. The generator inside has the type `(event: string) => Generator<…>`, which does not fit and
never will; the type of `const record` does.

*(step 0, the `[check]` answered)* `Sem::fits` (`sem/resolve.rs`) takes the type of `get_symbol_of_declaration_exported(node_of(target))`.
A wrapped def's node is its **function** (the outline's `hold` sets `Entry.node` to the wrapped function's span, `outline.rs`), so today
`fits` compares the generator's type and would mark every right answer. The fix: for a def with `wrappers`, `fits` takes the symbol of the
holder's declaration, found by the same walk up as §2.2 (one helper, two users).

*(step 2 decided)* The helper of 1b, `wrapping_calls(function, holder)`, needs the holder. `fits` has only the def, so the walk is split:
one function goes up from the function node through the carrying calls and answers the calls and the node it stopped at; `wrapping_calls`
checks that node is the holder and its initializer is the last call, and `fits` takes the node when it is a `VariableDeclaration`,
`PropertyDeclaration` or `PropertyAssignment` (otherwise `Unchecked`). Only for a def whose `wrappers` is not empty: any other def is read
as today.

*(step 0)* **What the tripwire cannot catch.** 03 §7 says the tripwire catches a row that says a value flows where it does not. For a W2
row it does not: the site's type comes from the holder (the value flowed unchanged), and the holder's type is what `fits` now reads, so
they agree whatever the row says. A W2 row that lies (a `flow` written for a wrapper that returns something else) draws a wrong edge that
nothing marks. A check at the holder (the function's type against the holder's) would refuse the shipped rows themselves: they exist
where the types do not say it (`memo`'s result is a `NamedExoticComponent`, not the function; whether a function's type is assignable to
it is not checked). This is the same trust a written row has everywhere ([03](03-the-design.md) §7, last line: a stub cannot hurt a
name, a site the engine resolved, another project); `stubs check` lists the rows a project uses. 03 §7 is amended to say so.

What the tripwire row proves instead: a right wrapped value is **not** marked (`wrapped-value`), and with `fits` reading the function's
type (the mutation) it is.

## 5. Policy rows and fixtures

Written into `languages/typescript/docs/policy.md` by the supervisor **before** the coder runs, each with its fixture source and the
expected tree written by hand (the policy test reads the file). Wrappers are declared in the fixture's fake package `wrapkit`
(`fixtures/wrapped/node_modules/wrapkit/index.d.ts`, which gains `id`, `keep`, `program`, `memo`); no real library name appears in a test.

*(step 0)* The first table is rendered with `common::engine_options()` (`Precision::Default`), so each of its rows is already the
`--engine-only` answer; the context table renders off and on. And `Project::open` gives the shipped stubs only: **the policy and context
tests gain a fixture's own stubs**, every `stubs/*.toml` under the fixture's root, read as the user's rows (`Stubs::shipped().with(…)`,
as `typescript-cli --stubs` does). Step 1 builds that in the test helpers.

| Row | Table | Shows |
|---|---|---|
| `wrapped-call` (exists; it pins the leaf since W1b) | first | **changes**: `record("x")` reaches the def `record` (class 2, `fn` of `wrapkit`). The one existing expectation W2 flips |
| `wrapped-jsx` (exists) | first | **unchanged**, now said why: `wrapkit`'s `forwardRef(render: (props, ref) => …): (props) => …` is class 3 (the two take different parameters) and no row names it, so `<Fwd n={1} />` stays the `External` `forwardRef()` |
| `member-store` (exists, context) | context | **unchanged**: `create<Count>()(…)` has no row (§2.3) |
| `wrapped-call-identity` | first | class 1: `const f = id(() => { a(); }); f()` reaches `f`, and `a` is under it |
| `wrapped-call-kept` | first | class 2, curried: `const f = keep("n")(function* (x: string) { a(); }); f("x")` |
| `wrapped-call-other` | first | class 3, no row: `const p = program(function* () { a(); }); p()` stays as today |
| `wrapped-call-row` | first | class 3 by type, and the fixture's stub says `flow = ["arg0 -> return"]` for it: reaches |
| `wrapped-call-row-off` | first | class 1 by type, and the fixture's stub says `flow = []`: stays as today |
| `wrapped-call-chain` | first | `const f = id(() => {…}).pipe(g); f()` and `const h = keep("n")(function* () {…})("o"); h()`: §2.2, both counted `wrapped_call_not_outermost` |
| `wrapped-call-nested` | first | D88: `const C = memo(fwd((p: P) => { a(); }))` where both rows say so: `C()` reaches `C`; `const D = memo(program(…))`: `D()` stays (one wrapper has no row) |
| `wrapped-jsx-row` | first | `const Row = memo((props: Props) => { a(); })`, `memo` with a row in the fixture's stub: `<Row />` reaches `Row`. (A **named** function expression inside `memo` is a def by the older rule and is not this row) |
| `wrapped-call-member` | first | `const api = { load: id(() => { a(); }) }; api.load()`: a D21 holder, `PropertyAssignment` |
| `wrapped-value` | context | `const o = { record }; o.record("x")`, and `record("x")` beside it: off, the direct call reaches `record` and `o.record("x")` is as today; on, both reach `record`, **not marked** `value_type_mismatch` |

Dropped from the first draft: `wrapped-engine-only` (the first table is engine-only already; `wrapped-value` shows off and on), and
`wrapped-tripwire` as "a row that lies is marked" (§4: it cannot be). The tripwire's guard is proof 5's mutation on `wrapped-value`.

## 6. Proofs and the measure

1. **The rows of §5**, and the whole suite. `wrapped-call` is the only existing expectation that changes; any other is a stop.
2. **The edge dump** (`TS_SWEEP_EDGES`, built for W1's proof 4), before and after, on the Effect probe, on the compiler sample and, by
   the supervisor, on V-NOC: every changed site was a `LibraryMade` leaf or a `function_typed_value` whose callee is a holder, and is
   now a `Def`. No site that had a `Def` target changes. No site loses a target.
3. **The Effect probe:** the tree of `start` reaches `onTurn`; the tree of `make` shows `record → send → hash`.
4. **The counters:** `library_made_function` and `function_typed_value_from_call_result` fall; `wrapped_call_not_outermost` is new;
   nothing else moves (the uncovered counters in particular, §3b). On V-NOC the fall is compared with spike A's 95 class-1 wrappers
   (their call sites, not the wrappers, are what changes: the number is read, not predicted).
5. **A guard removed, a row red:** remove §2.2's walk (accept any holder), and `wrapped-call-chain` fails; ask only the outermost
   wrapper, and `wrapped-call-nested`'s `D` fails; let the derived row win over the written one, and `wrapped-call-row-off` fails; let
   `fits` read the function's type, and `wrapped-value` is marked.
6. **Cost** on V-NOC and on T3 with Effect linked: the cold request and peak memory, before and after. `row_at` is asked once per
   holder, not per site (§3c); the stub table is built in a request only when a wrapped name is called.

## 7. Steps

| # | Do | Proof |
|---|---|---|
| 0 | (supervisor) Q-WF5 answered and recorded (D84); this file re-read against `4260788`; the two `[check]`s of §3 and §4 answered here; the rows of §5 in `policy.md` | **done 2026-12-10** (rows: `policy.md`, `wrapped-call` … `wrapped-jsx`, and `wrapped-value` in the context table) |
| 1 | the fixture's stubs in the test helpers; `Sem` owns the stubs (§3c); `Sem::wrapped_named` with its per-holder answer; rule §2 in the resolver | the first-table rows of §5. **Done**: 1a `8a10c1c`, 1b `68dbf43`, accepted 2026-12-10 (705 passed; only the named flips; mutations a, b, c red) |
| 2 | `READ_SENTENCES` and `READS_ROW_WITHOUT_SENTENCE` (below); the same rule in `sem/flow.rs`: `expr_of` and `pass_to` (§3b), with the map; `fits` reads the holder's type (§4) | `wrapped-value`'s "on" half |
| 3 | the proofs 2 to 6 | the dumps; the counters. **Done** 2026-12-10 (§8: coder's 2–4, supervisor's V-NOC, T3 and cost) |
| 4 | (supervisor) `policy.md` as built, `engine/15-stubs.md`, 03 §7 amended, the tag notes | reviewed. **Done** 2026-12-10; tag notes drafted (`handoffs/stubs/tag-notes-typescript-v0.6.0.md`, the supervisor's notes) |
| | **tag**, the owner's | calls of wrapped names resolve; the default trees changed |

Next: [08 step S3](08-s3-values-through-a-library.md)

## 8. As built

**Step 1** (1a `8a10c1c`, 1b `68dbf43`, accepted 2026-12-10). As §2 and §3 say, with these facts of the code:

- `Sem::wrapped_named` is in `sem/handed.rs` and answers a `WrappedName { defs, not_outermost }`, not a bare list, so the caller can count
  the site; the answer per holder is `Sem.wrapped_rule` (`Held::{Is, Not, NotOutermost}`); the walk is the free function `wrapping_calls`.
  `callee_found` asks it after `declarations_of` answers empty, skipping `new` and decorator sites; `SiteFacts.wrapped_not_outermost` is
  counted in `walk.rs` (`note_body`, `wrapped_call_not_outermost`).
- `Sem` owns the stubs (`with_stubs`, `Sem::stubs`); `matched`, `row_at`, `stub_report` and `stubs_missing` take none, and `Matched.digest`
  is gone. `Sem::open` alone has `Stubs::none()`: the Sem-level tests (and `calls/keyed.rs`'s bit-off snapshots) run without shipped rows.
  Every program a user can open (`Project::open`, `open_with`, a session's open and reload) gets its stubs through `Project`.
- The test helpers read a fixture's `stubs/*.toml` (`common::fixture_stubs`, `open_fixture`). `stubs check` on `fixtures/wrapped`: 3
  matched, 0 idle, 0 broken. Every new snapshot showed the row's "Before W2" in 1a; 1b changed only the named flips.

**Decided after step 1: the sentences W2 reads.** `stubs/model.rs` `READ_SENTENCES` was still empty, so `stubs check` said of
`arg0 -> return` "read; not used by this version", now false. Step 2 puts `arg0 -> return` and `return wraps arg0` in it (its own comment
said W2 would), and `READS_ROW_WITHOUT_SENTENCE` becomes true: a written row with no sentence (`flow = []`) switches the derived row off at
a wrapping call, which W2 reads (`wrapped-call-row-off`). The guide (`languages/typescript/docs/stubs.md`) marks the two sentences and an
empty row "fixed" at step 4.

**Step 2, a change the prompt did not list (decided 2026-12-10).** With the layer's change, the bit-off snapshots (`captures`, `locals`,
`modules`, `relevance`) of row `wrapped-capture` show the leaf `register` in `start` with a non-zero context digest, the one `wrap`
already had; no edge changes and `wrapped-capture.txt` is unchanged. It is W2's answer: `wrap` is class 2 there, so the name `record`
in `register(record)` is the def `start.<locals>.record`, the same function `wrap(() => …)` is handed, and a leaf's key holds the
functions its arguments are. Blessed, after the coder confirms the cause by mutation.

**Step 2's mutations (2b `64e06a6`).** (d) `fits` reading the function's own type did **not** turn `wrapped-value` red: `record`
returned nothing, and `(e) => Generator<…>` is assignable to `(e) => void`. The coder's probe (`return 1;` in `record`'s body) made it red
(`value_type_mismatch` 1), so the row's fixture now returns a value (policy.md, decided 2026-12-10). (e) `expr_of` returning the wrapped
defs directly, without `field_read`, gave the same `Panel.run` tree: no constructor writes `load`, so the field read and the def are one
answer. The D75 path for a wrapped field is **not guarded by a row**; it is the same code as for any function a field holds (the defs
take the place of `functions`), which review checks. A row for it would need a constructor that writes the field; not added.

**Step 2** (2a `bbf1032`, 2b `64e06a6`, fixture `694bc01`; accepted 2026-12-10; 705 passed). As §3b and §4 decided: `FileDefs`
keeps `wrapped_by_name`; `expr_of` and `pass_to` take `wrapped_named(..).defs` in place of `functions`; `carrying_calls` answers the calls
and the node the walk stopped at, `wrapping_calls` and `Sem::fits` both use it. `READ_SENTENCES` holds the two sentences and
`READS_ROW_WITHOUT_SENTENCE` is true; the CLI's `stubs check` snapshots lost their 29 "read; not used" lines for them. `Panel.load` counts
in `IN_A_CLASS_BODY` (2 → 3), not `LED_TO`. Mutation (d) is red since `694bc01`; the cause of the `register` digest was confirmed by undoing
the `expr_of` change alone (the six bit-off snapshots went back).

**Proof 2, the edge dumps** (layer off, depth 1, `TS_SWEEP_FILE_CODE=1`; before `sweep-w1c`, which has the same edges as the code before
1a because S1 and S2 change no graph; after, 2b's code; files in `corpus/proof4/`, V-NOC's in `corpus/proof4/w2/`):

| Project | Edge lines | Sites changed | From | To | Lost / gained / other |
|---|---|---|---|---|---|
| Effect probe | 37 | 3 | `external effect Effect.fn()()` | def (`onTurn`, `send` ×2) | 0 / 0 / 0 |
| compiler sample | 56,669 | 71 | `unresolved function_typed_value` | def: 70 calls of 12 `memoizeOne(…)` holders in `nodeFactory.ts`, 1 in `moduleSpecifiers.ts` | 0 / 0 / 0 |
| V-NOC (supervisor, `f4d6e154`) | 7,266 | 47 | 38 `function_typed_value`, 9 `external react (React.)forwardRef()` | def, 34 defs (mostly `useCallback`, then `useEffectEvent`; `forwardRef` through the shipped `wraps` row) | 0 / 0 / 0 |

`memoizeOne` is the compiler's **own** function (`core.ts`): a wrapper written in the project is read by its derived class too
(`row_at`'s `ProjectName` case, 06), so W2 links through it as Python links through a decorator that keeps the signature. No `Def` target
changed anywhere. **Proof 3**: the Effect probe's `start` ▸ `onTurn` (its call of the service stays open: S4), and `make` (in
`src/store.ts`) ▸ `make.<locals>.record [Passed]` ▸ `send` ▸ `hash`. **Proof 4**, compiler: `function_typed_value`,
`function_typed_value_from_call_result` and `unresolved` −71 each; `contexts` and `frontier` +71 (the reached defs are walked);
`wrapped_call_not_outermost` 0; no uncovered counter moved. Effect probe: `library_made_function` 3 → 0, `contexts` 20 → 23. V-NOC's 38
calls of class-1 holders are fewer than spike A's 95 class-1 **wrappers**; why (holders handed over rather than called by name is the
likely reading) is **not checked**. Read, not predicted.

**Proof 6, the cost** (supervisor, 2026-12-10, release builds: before `cli-s2d` / `sweep-w1c`, after `cli-w2` / `sweep-w2` built from
`694bc01`; `/usr/bin/time -l`). The coder's first `cli-w2`/`sweep-w2` were **dev** builds (23.5 MB against 19.2 MB, our crates at
`opt-level = 1`) and showed +17% to +25% instructions even for opening a project with no request; they were replaced by release builds,
and every number below is release against release.

| Run | Before | After |
|---|---|---|
| V-NOC, cold request `useNodeHandlers` (3 runs) | 2.36–2.84 G instr., 103–106 MB | 2.37–2.41 G, 105–106 MB |
| V-NOC sweep, layer off (3 runs) | 5.23–5.31 G, 150–154 MB | 5.24–5.28 G, 148–151 MB |
| V-NOC sweep, layer on (3 runs) | 5.90–5.92 G, 156–160 MB | 5.95–5.96 G, 156–158 MB |
| T3 server (Effect linked), sweep, layer off (1 run) | 71.9 G, 1,149 MB, 7.1 s | 71.1 G, 1,148 MB, 6.4 s |
| T3 server, sweep, layer on (1 run) | 116.7 G, 1,433 MB, 10.5 s | 121.8 G, 1,427 MB, 11.6 s |

Flat, except T3 with the layer on: +4% instructions, no more memory, from the defs the layer now reaches. The stub table is not the
cost: a cold request with `--no-shipped-stubs` costs what one with them does.

**T3's edge dumps** (`corpus/proof4/w2/t3-p{0,1}-{w1c,w2}.edges`). Layer off: 4,151 sites changed, one line for one line, each to a
`def`: 3,085 `external effect Effect.fn()()`, 835 `Effect.fnUntraced()`, 49 `Effect.fn()`, 179 `function_typed_value`. No site lost or
gained a line; no `def` target changed (the three `def` lines `diff` shows are its alignment of sorted files: each is on both sides).
Layer on: the same, and three sites gain lines. Two in `AgentSessionScanner.ts` (`yield* discover(…)`) draw the three
`Effect.fn` holders `discover…Transcripts` a variable holds, unmarked. **One is marked**: in `provider/CodexProvider.ts`
`checkCodexProviderStatus`, `yield* probe({…})`, where `probe` is a parameter with a declared function type and the default
`= probeCodexAppServerProvider` (an `Effect.fn` holder): the layer draws the holder (D72, defaults joined) and the tripwire marks it
`value_type_mismatch`. TypeScript checks a default against its parameter's type, so if T3 compiles the mark is false; whether tsrs's
assignability differs from tsc's there, or T3 has a type error, is **not checked** (coder's probe, below).

**The T3 mark, probed** (coder, 2026-12-10, a reverted patch on a release build). `fits` stopped at the holder's `VariableDeclaration`
(the right node). The holder's type and the parameter's print alike, `(input: {…}) => Effect<…>`, and are not assignable either way: the
holder's `Effect` has `E = unknown` and `R = unknown`, and `R = unknown` does not fit the services the parameter requires. tsrs's own
diagnostics of `CodexProvider.ts` report the default itself (TS2719 / TS2375 over `= probeCodexAppServerProvider`), because the file's three
imports of the workspace package `effect-codex-app-server` do not resolve in this checkout (TS2307: `t3code-effect/node_modules` links
`effect` and not that package), so the generator's yields are `any`/error values. **The mark is right for this checkout**: the default does
not type-check here, and the tripwire says so. Not checked: that tsc gives the same error, and that linking the package removes the mark.
