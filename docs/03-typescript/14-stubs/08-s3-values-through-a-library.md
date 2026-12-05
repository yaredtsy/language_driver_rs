# 03.14.8 Step S3: values through a library call

```
S3  (an outline: its design is finished after S0 and TC6)
├── 1. what the user sees
├── 2. the one place ───────────── `eval(Call)` on an external target
├── 3. reading a sentence as a value ── place by place
├── 4. a program and its result ── `await`, `yield*`, a generator's `return`
├── 5. `keeps`: the trust rule
├── 6. `library_bind` becomes a row
├── 7. what is counted
├── 8. fixtures
└── 9. steps, and what must be designed first
```

> **This file is an outline.** It depends on TC6 ([`12-context-layer/10-tc6-return-values.md`](../12-context-layer/10-tc6-return-values.md)),
> which is not built, and on S0's spike 3 (which sentences real rows need). The supervisor completes it when both are known; a change
> to §3 or §4 goes to the owner for Fable first.

**Depends on:** S2; TC6 steps 1 to 6 (return values, `Expr::Call`, module constants). **Conditions:** C5, C6, C7, C8, C12, C16, C19.

## 1. What the user sees

| Code | Before | S3 |
|---|---|---|
| `const pick = useMemo(() => handlers[kind], [kind]); pick()` | unresolved | what the arrow returns (class R) |
| `const make = Effect.gen(function* () { return { run }; }); const api = yield* make; api.run()` | unresolved | `run` |
| `const m = useMutation({ mutationFn: save }); m.mutate(x)` | unresolved | `save` (a `wraps` row between two members) |
| `const o: Api = { run }; console.log(o); o.run()` | `run`, and one unresolved `function_typed_value` beside it: D66 opened `o` (probed 2026-12-05 with `cli-w1-4a`; without the `console.log` line there is no unresolved) | `run` alone (a `keeps` row) |
| `const [open, setOpen] = useState(false); setOpen(true)` | the leaf D56 gave it | **unchanged** (C21) |

## 2. The one place

TC6 §4 evaluates a call used as a value:

```
eval(Call(i)) = join over the targets of site i:
    Call(g, key)   → returns(g, key)
    External       → unknown, counted `external_call_result`          ← S3 answers here
```

S3 replaces that line: for an `External` target, `row_at(site)` ([06](06-s2-finding-the-function.md)); if a row has a `flow` sentence
whose right side starts at `return`, evaluate it (§3); else unknown, as before. `external_call_result` then counts only what no row
answered, **by declaration**, which is the list `stubs missing` prints.

`11-later.md` §4.2 asked for exactly this: "an external call's value is produced in one place, so a table has one place to answer".

## 3. Reading a sentence as a value

For a sentence `A -> return…` at a call site, the value of the call is built from the value at `A`:

| Left side | Its value |
|---|---|
| `arg`*n* | `eval` of the n-th argument (a spread argument: unknown) |
| `this` | `eval` of the receiver |
| `outer.arg`*n* | `eval` of the n-th argument of the callee's own call |
| `….return` | for each function in the value: what it returns. A def: `returns(g, key)` of TC6, with a key that says nothing of its parameters. An anonymous function: `[design]` below |
| `….result` | the same value (§4) |
| `….member(k)` | the member `k` of each object in the value (TC4's reading) |
| `….param`*n* | not a value on the left side |

and the right side says where it lands:

| Right side | The call's value |
|---|---|
| `return` | the value |
| `return.result` | the value (§4) |
| `return.member(k)` | an object whose member `k` is the value, **open** (the library's object has members we do not know) |
| `return.return`, `return.param0…` | a function the library made. It has no def, so the layer has no value for it today |

**`[design]`, before this step is built:**

1. **What an anonymous function returns.** `useMemo(() => v)` and `Effect.gen(function* () { return v })` pass an anonymous function, or
   a wrapped def (since W1, the generator in `const make = Effect.gen(function* …)` is the def `make`, so `returns(make, key)` is
   TC6's). The case with no def (the call is not held by a name) needs the value of an `Anon`'s `return`: its `return` expressions are
   in the table of the def it is written in. TC6's file does not say this case; the supervisor adds it there or here.
2. **A function the library made, as a value** (`return.return`, `return.param0`): zustand's hook (C15) and `useMutation`'s `mutate`
   (C16). It needs a value that means "a library function, and this row says what calling it does". One new variant of `One`, or
   nothing until TC7. **This is the question S0's spike 3 and spike 5 size**; it is not designed here.
3. **`wraps` between members** (C16): depends on 2.

Every value that came through a row is **open** unless the row's function is class 1 by its types: the engine's answer stays beside
what is known. A written row is a statement about a library, and D66's reasoning applies to it.

## 4. A program and its result

The layer keeps one value for a program and for what it gives. TC6 decides it for a promise: "`await e` is `e`'s value". S3 adds:

| Expression | Its value |
|---|---|
| `yield* e` | `e`'s value. In JavaScript the value of `yield* e` is what the delegated iterator returns, so this is the language's rule, not Effect's |
| `yield e` (no star) | unknown: it is what the consumer sends in |
| a call of a generator function | what its `return` statements give. TC6 says "a generator returns unknown": S3 changes that line, and its fixture `return-generator` |

So `.result` adds nothing to a value. Its two uses: it tells the reader of a row that the value is taken after the program ran; and on
a key it is where the read happens (S4).

**Not in this step:** an edge for `yield* loadId` (W4 of the wrapped-functions plan, "running a value"). S3 gives `yield* loadId` its
**value**; whether the tree shows `loadId` as run there is W4's question and stays open.

## 5. `keeps`: the trust rule

TC4 opens an object that is passed to a call the layer cannot read (`trust.rs`; D66: "revisit only if the layer can read what the
library does"). With S3: when the call's target is external and its row has `keeps` for that argument, the object is not opened by that
call. Nothing else in the trust rule changes. `[check]` the name of the counter that says how many objects a library call opened, and
report it before and after: it is the ground of C19.

## 6. `library_bind` becomes a row

`sem/flow.rs` recognises `f.bind(…)` in code, by the declaration of `Function.prototype.bind`. With S3 it is the first row of
`stubs/lib.toml`:

```toml
[[function]]
module = "typescript:lib"
name   = "Function.bind"
flow   = ["this -> return"]
```

and `library_bind` is deleted, with its callers asking the row. `CallableFunction.bind` and `NewableFunction.bind` are two more rows
(or one row with three names, if the format gets `names`: decided at S0). The existing fixtures of bound functions must not move: that
is this step's proof that a row can replace hand-written code.

## 7. What is counted

In `Stats.language`, each a name the breakdown prints:

| Counter | Counts |
|---|---|
| `external_call_result` (TC6's) | a library call whose value was needed and no row answered |
| `stub_value_derived`, `stub_value_shipped`, `stub_value_user` | a call's value given by a row, by where the row came from |
| `stub_step_unfit` | a step that met a value it does not apply to (`.return` of an object) |
| `stub_kept_closed` | an object a `keeps` row left closed |
| `value_type_mismatch` (the tripwire's) | unchanged: a row that lies shows here |

## 8. Fixtures

`stub-identity` (written) · `stub-returns-what-it-returns` (class R) · `stub-program` (`gen`-like, held by a name) ·
`stub-program-inline` (not held: §3 design 1) · `stub-yield` · `stub-await` · `stub-member-in` (`arg0.member(k) -> return`) ·
`stub-member-out` (`arg0 -> return.member(k)`, open) · `stub-keeps` and `stub-keeps-not` (the same code with no row: opened) ·
`stub-bind` (the old `bind` fixtures, unchanged) · `stub-wrong` (a row that lies: the tripwire) · `stub-unfit` · `stub-no-row`
(unknown, counted) · `stub-user-over-shipped`. Each uses a fake package; the shipped rows have their own fixtures beside their file.

## 9. Steps, and what must be designed first

| # | Do | Proof |
|---|---|---|
| 0 | (supervisor, then Fable for 1 and 2 of §3) complete this file from S0's answers and TC6 as built | the owner's yes |
| 1 | `eval(Call)` on `External` asks `row_at`; sentences with `arg`, `this`, `return`, `.member` | `stub-identity`, `stub-member-*`, `stub-no-row` |
| 2 | `.return` of a def and of a wrapped def; class R | `stub-returns-what-it-returns`, `stub-program` |
| 3 | `yield*`; a generator's `return` | `stub-yield`, TC6's `return-generator` re-written |
| 4 | `keeps` in the trust rule | `stub-keeps`, `stub-keeps-not` |
| 5 | `library_bind` → a row | the bound-function fixtures unchanged |
| 6 | the counters; `stubs check --used` | the snapshot |
| 7 | the four projects and T3 with Effect linked | the per-site measure; `external_call_result` by declaration; the cost |
| 8 | (supervisor) `policy.md`, `engine/15-stubs.md`, `docs/stubs.md` | reviewed |

Next: [09 step S4](09-s4-keys-and-services.md)
