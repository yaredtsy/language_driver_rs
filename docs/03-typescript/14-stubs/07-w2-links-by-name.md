# 03.14.7 Step W2: links by name

```
W2  (the first step that changes a graph)
├── 1. what the user sees
├── 2. the rule
├── 3. where it goes in the code ──── the resolver, for every precision; the layer's value of the name
├── 4. the tripwire and a wrapped def
├── 5. policy rows and fixtures
├── 6. proofs and the measure
└── 7. steps
```

This is step W2 of the wrapped-functions plan ([`13-wrapped-functions/06`](../13-wrapped-functions/06-recommendation.md) §3), which had
no working file. It is written here because its evidence is a **row**: derived from the wrapper's types, or written in a stub.

**Depends on:** W1 tagged (`typescript-v0.5.0`), S2, and the owner's answer to **Q-WF5** (may a call of a wrapped name reach the wrapped
def). The text below assumes yes. **Does not need TC6.**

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

> A call, a `new` or a JSX element whose callee is **a name that holds a wrapped def** reaches that def, when the row of the wrapping
> call says the name is the function.

In full:

1. **The callee is a name of a holder.** The callee (an identifier, or a property access the engine resolves to one declaration)
   resolves to a declaration that is the holder of a def with wrappers. This is the lookup W1b built for hand-overs: the def with a
   non-empty `wrappers` whose `name_range` is the declaration's name ([`13-wrapped-functions/09`](../13-wrapped-functions/09-w1b-ownership.md) §2.2).
   The outline's answer is used; the wrapping shape is not read a second time.
2. **The wrapping call is the whole value.** The call that takes the function is the outermost call of the holder's initializer:
   `wrap(f)`, `wrap(opts)(f)`. For `wrap(f).pipe(g)` the name holds what `pipe` returned, so the rule does not apply; counted
   `wrapped_call_not_outermost`.
   **If a wrapper inside a wrapper names its function** (Q-WF9,
   [`13-wrapped-functions/10`](../13-wrapped-functions/10-w1c-members-written-in-place.md) §7; asked 2026-12-06): for `memo(forwardRef(f))` the rule
   must hold for **every** wrapper between the name and the function, each by its own row. `create()(devtools(f))` then stays a leaf,
   because `create()` has no such row. Not designed; a `[design]` item for this step if the answer is yes.
3. **The row of the wrapping call says so** ([06](06-s2-finding-the-function.md) `row_at`):

| The row has | Means | The site |
|---|---|---|
| `flow: arg0 -> return` (class 1, or written) | the name **is** the function | reaches the def |
| `wraps: return wraps arg0` (class 2, or written) | calling the name calls the function with the same arguments | reaches the def |
| anything else, or no row | the name is something else | as today |

Both kinds of row give the same edge: a plain call edge. Core stamps one basis per language (D70), so there is nothing to tell them
apart with, and no new mark. It is Python's rule for a decorated function whose decorator keeps the signature (`interp/bind.rs`,
`decorator_changes_signature`), with the row in the place of Python's list.

**What a row can do here that types cannot.** `memo(C)` and `forwardRef(f)` are class 3 by their types. The shipped rows of
[03](03-the-design.md) §2.4 say what they do, and `<Row />` reaches the component. And the other way: a project that knows its
`<T>(f: T): T` wrapper returns something else writes `flow = []`, and its calls stay leaves.

## 3. Where it goes in the code

**(a) The resolver, at every precision.** In `sem/resolve.rs`, where a site's declarations become `Resolved`: today a name bound from
a library call gives `Resolved::LibraryMade` (D56) or `Unknown(FunctionTypedValue)`. Before that answer, ask rule §2; if it holds,
answer `Resolved::Def(the wrapped def)`. It is a fact about a name, not about a context, so it does not wait for the layer and is the
same with `--engine-only`. This changes the default graph: the tag notes say so.

`[check]` before the prompt: the exact place. W0 found that the callee path drops the class-1 declaration in `declarations_of_signature`
(`sem/hierarchy.rs`); the rule must be asked where the **name** is still at hand, not after the signature's declaration replaced it.

**(b) The layer's value of the name.** In `sem/flow.rs`, where an expression becomes an `Expr`: a name that satisfies rule §2 is
`Expr::Def(the wrapped def)`, not a variable whose value is an unknown call. So `{ record }`, `use(record)` and
`const r = record; r()` carry the def as any function. S4 needs exactly this: the object bound to a key has `record` as a member.

One function decides (a) and (b): `Sem::wrapped_name(declaration) -> Option<DefId>`. A second reading of the rule is the bug to refuse
in review.

**Not touched:** the outline (no name changes, rule 1 of [01](01-the-idea.md) §4); the hand-over rule of W1b; `callable_declarations`
for callee resolution in general.

## 4. The tripwire and a wrapped def

The tripwire asks: does the function the layer draws fit the type the engine gives the site? For a wrapped def the question must be
asked of the **holder's** type. `record` is drawn at `analytics.record("x")`, where the engine's type is the service's
`(event: string) => Effect<boolean>`. The generator inside has the type `(event: string) => Generator<…>`, which does not fit and
never will; the type of `const record` does.

- `[check]` where the tripwire takes a def's type today, and give a wrapped def its holder's declared type there.
- A fixture where the holder's type does **not** fit the site (a wrong written row) must be marked `value_type_mismatch`: this is the
  proof that a wrong row is caught ([03](03-the-design.md) §7).

## 5. Policy rows and fixtures

Written into `languages/typescript/docs/policy.md` by the supervisor **before** the coder runs, each with its fixture source and the
expected tree written by hand (the policy test reads the file). Wrappers are declared in the fixture's fake package; no real library
name appears in a test.

| Row | Shows |
|---|---|
| `wrapped-call` (exists; it pins the leaf since W1b) | **changes**: `record()` reaches the def. The one existing expectation W2 flips |
| `wrapped-call-identity` | class 1: `const f = id(() => { a(); }); f()` reaches `f`, and `a` is under it |
| `wrapped-call-kept` | class 2, curried: `const f = keep("n")(function* (x: string) { a(); }); f("x")` |
| `wrapped-call-other` | class 3, no row: `const p = program(function* () { a(); }); p()` stays as today |
| `wrapped-call-row` | class 3 by type, and a row in the fixture's stub says `flow: arg0 -> return`: reaches |
| `wrapped-call-row-off` | class 1 by type, and the fixture's stub says `flow = []`: stays a leaf |
| `wrapped-call-chain` | `const f = id(() => {…}).pipe(g); f()`: rule §2.2, counted |
| `wrapped-jsx` | `const Row = memo((props: Props) => {…})` with the row: `<Row />` reaches `Row`. (A **named** function expression inside `memo` is a def by the older rule and is not this row) |
| `wrapped-call-member` | `const api = { load: id(() => {…}) }; api.load()`: a D21 holder |
| `wrapped-value` (context) | `const o = { record }; o.record("x")` with the layer on: reaches `record` through the object |
| `wrapped-tripwire` (context) | §4: a row that lies; the site is marked and counted |
| `wrapped-engine-only` | `wrapped-call-kept` with `--engine-only`: the same tree |

## 6. Proofs and the measure

1. **The rows of §5**, and the whole suite. `wrapped-call` is the only existing expectation that changes; any other is a stop.
2. **The edge dump** (`TS_SWEEP_EDGES`, built for W1's proof 4), before and after, on the Effect probe, on the compiler sample and, by
   the supervisor, on V-NOC: every changed site was a `LibraryMade` leaf or a `function_typed_value` whose callee is a holder, and is
   now a `Def`. No site that had a `Def` target changes. No site loses a target.
3. **The Effect probe:** the tree of `start` reaches `onTurn`; the tree of `make` shows `record → send → hash`.
4. **The counters:** `library_made_function` and `function_typed_value_from_call_result` fall; nothing else moves. On V-NOC the fall is
   compared with spike A's 95 class-1 wrappers (their call sites, not the wrappers, are what changes: the number is read, not predicted).
5. **A guard removed, a row red:** remove §2.2, and `wrapped-call-chain` fails; remove the precedence of the written row, and
   `wrapped-call-row-off` fails.
6. **Cost** on V-NOC and on T3 with Effect linked: the cold request and peak memory, before and after. `row_at` is asked once per
   holder, not per site.

## 7. Steps

| # | Do | Proof |
|---|---|---|
| 0 | (supervisor) Q-WF5 answered and recorded; the rows of §5 in `policy.md`; the two `[check]`s of §3 and §4 answered here | the owner's words in the decision row |
| 1 | `Sem::wrapped_name`; rule §2 in the resolver | `wrapped-call*`, `wrapped-jsx`, `wrapped-call-member`, `wrapped-engine-only` |
| 2 | the same in `sem/flow.rs`: the name as a value | `wrapped-value` |
| 3 | the tripwire reads the holder's type | `wrapped-tripwire` |
| 4 | the proofs 2 to 6 | the dumps; the counters |
| 5 | (supervisor) `policy.md` as built, `engine/15-stubs.md`, the tag notes | reviewed |
| | **tag**, the owner's | calls of wrapped names resolve; the default trees changed |

Next: [08 step S3](08-s3-values-through-a-library.md)
