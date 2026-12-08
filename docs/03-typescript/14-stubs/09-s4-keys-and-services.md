# 03.14.9 Step S4: keys (services, context)

```
S4  (an outline: this is W3 of the wrapped-functions plan, redesigned)
├── 1. what the user sees
├── 2. what a key is
├── 3. what a read gives ───────── the question that is yours: Q-ST1
├── 4. how the layer computes it ── a value per key, from the key's own file, once
├── 5. the film's path, step by step
├── 6. what is counted, and how the site is drawn
├── 7. fixtures
├── 8. steps, and what must be designed first
└── 9. what this does not do
```

> **This file is an outline.** It depends on S3, on S0's spike 4 (where keys are bound; what `yield* Key` is to the checker), and on
> your answer to Q-ST1. The supervisor completes it; §3 and §4 go to the owner for Fable if the spike contradicts them.

**Depends on:** W2 (a wrapped name is its def, as a value), S3 (a program's value, `yield*`). **Conditions:** C10, C11, C12, C13.

## 1. What the user sees

```ts
export class Analytics extends Context.Service<Analytics, { record: (e: string) => Effect<boolean> }>()("Analytics") {}
export const make  = Effect.gen(function* () { const record = Effect.fn("record")(function* (e: string) {…}); return Analytics.of({ record }); });
export const layer = Layer.effect(Analytics, make);

export const onTurn = Effect.fn("onTurn")(function* (t: string) {
  const analytics = yield* Analytics;
  yield* analytics.record(t);          // ← today: unresolved, function_typed_value
});
```

| Site | Before | S4 |
|---|---|---|
| `analytics.record(t)` | unresolved | `make.<locals>.record`, **and the site stays marked open** (§6) |
| `useContext(ThemeContext).toggle()` with `createContext({ toggle })` | unresolved | `toggle`, open |
| a service with no bind in reach of the rule of §3 | unresolved | unchanged |
| a service of a library (`FileSystem`) | an external leaf | unchanged |

## 2. What a key is

A **declaration of the project** that a library uses as the name of a stored value ([03](03-the-design.md) §2.5): the class
`Analytics`, the constant `ThemeContext`. Two kinds of sentence use it:

| | Sentence | Example |
|---|---|---|
| **bind** | `… -> key(P)` | `Layer.effect(Analytics, make)`: `arg1.result -> key(arg0)` |
| **read** | `key(P) -> …` | `yield* Analytics`: `key(this) -> this.result` · `useContext(Ctx)`: `key(arg0) -> return` |

`P` must be a name the checker resolves to one declaration. The key **is** that declaration: (file, position). No value is compared.

**Measured in S0** ([`engine/15-stubs.md`](../../../languages/typescript/engine/15-stubs.md), spike 4): a declaration is a key because a
**bind row names it** at some call, not because of its shape. The shape rule "a class extending a library call" also takes
`Schema.TaggedError` classes (960 on T3's server). A bind writes the key as a property access too (`Layer.mock(Ns.Key)(…)`, most test
binds), so `P` is a name or a property access that resolves to one declaration. A read by `yield*` is told from `yield*` of a program by
the operand's base chain (`Key` of `effect/Context`), not by `[Symbol.iterator]`, which is `Effect`'s for both.

## 2a. Before anything else: does the member have a name?

Added 2026-12-06. This step draws `onTurn → record` only when `record`, the member of the bound object, is a **def**. On the Effect
probe it is (`const record = Effect.fn("record")(function* …)`, then `return { record }`). T3 Code also writes members in place:

```ts
return LayoutCommandApprovals.of({
  isApproved: Effect.fn("LayoutCommandApprovals.isApproved")(function* (input) { … }),
});
```

`isApproved` is not in the outline (run on that file with `cli-w1-4a outline`: only `make`). A read of that key followed to its end
is "an anonymous function of `make`". A call of a known anonymous function is `Unresolved(anonymous_function_called)` (`policy.md`,
row `callback-two-arrows`; read there, not run for a key): a truer reason than `function_typed_value`, and no edge. By text, T3's server has 544 lines of the form `name: Effect.fn…(` and 2,118 of the form
`const name = Effect.fn…(`, outside tests.

So the key-read calls of S0's ground are the most this step can give on T3, not what it gives. **Measured on 2026-12-06** (S0 sitting
2c, `d76514c`, T3's server with Node's types linked; the supervisor's table): of 3,707 key-read calls, the member each ends at in the
binds of the key's own file.

| The call ends at | Sites | | What it waits for |
|---|---|---|---|
| a def (by name 1,255; a member of a `const` literal 22) | **1,277** | 34% | nothing: this step draws it |
| a function written in place (wrapped 709, arrow 280) | **989** | 27% | Q-ST5 |
| a bind whose value was not followed, or own-file binds that disagree | 894 | 24% | TC6 (the value of a project call), S3 (the value of a program); how many then end at a def is not known |
| nothing to draw (data, no such member, an interface's signature, a library's declaration) | 467 | 13% | |
| no bind in the key's own file | 80 | 2% | Q-ST1's other choices |

What the table says:

- **The step is worth building**: at least 1,277 edges on T3's server, each one the step `caller → service member` that is open today.
- **Rule (a) of Q-ST1 fits the code**: 98% of the calls have a bind in the key's own file.
- **TC6 and S3 are needed first**, as planned: a quarter of the calls pass through a value those two steps compute.
- **Q-ST5 is a quarter of the ground**, on top of every zustand store of V-NOC. It has its own row in [11](11-steps-and-decisions.md) §3.
- **Designed on 2026-12-06 as step W1c** of the wrapped-functions plan
  ([`13-wrapped-functions/10`](../13-wrapped-functions/10-w1c-members-written-in-place.md)). Joined to the outline's positions, the 989
  are: a wrapped member 709 (600 of them inside `return Svc.of({…})`), an arrow in a returned literal 173, an arrow inside
  `Svc.of({…})` 107. The rule proposed there names the first two groups: 804 to 871 of the 989, so this step's floor would be at
  least 2,081 of 3,707 calls (56%). The 107 stay open; a row cannot help them.

## 3. What a read gives: Q-ST1

A request starts at a def: `onTurn`. Its tree never passes `Effect.provide(layer)`, which is in `start`, above it. So at
`yield* Analytics` the layer has no bind in its context, and must say what the key holds. Three rules are possible:

| | A read gives | For | Against |
|---|---|---|---|
| **(a)** | **what the key's own file binds**: a default written in the key's declaration (`createContext(d)`), and every bind of that key in the file where the key is declared | it is D60: "the default the code itself writes". Local: one file is read. A mock in another file cannot change the edge. On T3's server 229 of 239 tags have their bind in their own file (text count, [02](02-the-conditions.md) C13) | a service whose implementation is only in another file is not resolved: 8 of 239 on T3's server, 8 of 92 in `packages` (18 more there have no bind anywhere) |
| (b) | every bind of the key in the program | resolves those too | a search of the whole program, which D60 forbids; the test doubles come back (192 of 239 tags have a bind in a test file); an edge changes when a file far away changes |
| (c) | nothing, unless the request passed a bind | exact | the entry is nearly always below the provider, so nearly nothing resolves |

**I recommend (a).** It is the same reasoning as a method asked as an entry: nobody constructed its object, so the layer builds one
from the class's own initializer and says so (D60). Here nobody provided the service, so the layer takes what the key's own module
provides, and the site stays open (§6).

The **exact** provider of a context (the bind the request really passed, `Effect.provide(layer)` above the entry, or a test's
`provideService`) is V4 of the old plan and C14: it would refine (a) where the request does pass a bind. Not in this step.

S0's spike 4 replaces the text counts with the checker's, and adds the shape of the bound value: (a) is only as good as the layer's
reading of that shape (a name of a wrapped def and an object literal are read by W2 and S3; a chain is C9).

### 3a. Can the program's own start be found and used?

Asked by the owner on 2026-12-08: the services are set up in `main`; a request that starts at `main` passes the setup, a request
that starts at some function does not. Can the setup be found and used anyway?

**Rule (a), decided as D85, is already a setup found without `main`**: it is found per service, not per program. Next to
`class Analytics` its file says `Layer.effect(Analytics, make)`, and that bind is what a read of `Analytics` gives when the request
passed none. The bind is found by its row, by declaration, wherever the request starts.

Where (a) is not enough, measured in S0 (T3's server, 3,707 calls of a service member, §2a):

| The key's own file | Sites | A read then gives |
|---|---|---|
| binds it, and the binds agree | 3,282 (89%) | that bind |
| has binds that disagree, or one that was not followed | 345 (9%) | every one of them, and the site open; how many truly disagree is not known |
| has no bind (the implementation is chosen elsewhere: one interface, several providers) | 80 (2%) | nothing; the site open |

For those two rows, only the program's start knows which implementation runs. It can be found without a guess, because **the start
is a call of a library function**, and a row can name it: `Layer.launch(layer)`, `NodeRuntime.runMain(program)`,
`Effect.provide(program, layer)`. By text, outside tests, T3's server has one `Layer.launch` (`src/server.ts`) and one `runMain`
(`src/binCli.ts`).

What stands between that call and "the bind of each key", also by text on T3's server: the wiring is not written at the start. It is
a tree of layers put together in many files: `Layer.provide(` 375 lines in 63 files, `Layer.provideMerge(` 167 in 27,
`Layer.mergeAll(` 96 in 30, nearly all inside `.pipe(…)`. Reading it is following values through library calls (S3) and through
the chain, which format v0 cannot say ([03](03-the-design.md) §2.6).

**So: possible, and a later step, not part of S4.** Two ways to use a start once it can be read, both kept for that step's design:

| | How | For | Against |
|---|---|---|---|
| the request names it | "the tree of `onTurn`, with what `runServer` provides": the driver passes a second def, the layer reads its binds first | exact, and the person's own statement, as a user's stub is; one request shape serves tests too ("with what this test provides") | the driver and its user must know the start |
| the analyzer finds it | the rows that start a program mark the starts; a key that (a) leaves open takes the bind of the start, when exactly one start outside tests binds it | nothing to configure | it reads a file far from the request for every such key, which is what D60 and choice (b) were turned down for; a script and a server are two starts |

Either way it only **fills what (a) leaves open**, and the site keeps its open mark. Before it is designed, S4's own
measure says how many sites that is with the real layer: at most 425 of 3,707 on T3 by the table above. **Not checked:** whether a
library with a container (`container.bind(X).to(Y)`, a module's `providers: […]`) keeps its binds beside the key at all; there (a)
may give little and this step would be the main road.

## 4. How the layer computes it

```
bound(key)  =  join of, for every bind sentence in the key's file whose key(P) resolves to this declaration:
                   the value at the sentence's left side, evaluated in the file's own code
               computed once per key, and kept: it is a function of the code alone
               always OPEN

a read       =  bound(key), when the read sentence's key(P) resolves to a declaration of the project
```

- It is the shape of TC6 §5 (a module constant made by a call): a value of the file's code, evaluated through the solver's handle by
  whichever walk asks first, and kept only when it read no unfinished context.
- **The binds of a file** are found while the file's table is built (`sem/flow.rs` already visits every call of the file's own code):
  a call whose row has a `-> key(…)` sentence is recorded with the key's declaration. No second pass, no search outside the file.
- A bind inside a function body (not at the top of the file) is recorded too, under the same key; its left side is evaluated in that
  function with a key that says nothing of its parameters. `[check]` with spike 4 how many binds are not at the top of a file.
- A `[[type]]` read (`yield* Key`): where `yield*` is evaluated (S3 §4), the operand's value is a class or a constant of the project;
  `sem` says whether its type is, or extends, the row's declaration ([04](04-s0-measure-and-spikes.md) spike 4 B decides how).

## 5. The film's path, step by step

`start → onTurn → record → send → hash`, on the Effect probe:

| Edge | Needs | Step |
|---|---|---|
| `start → onTurn` | `onTurn("t1")`: a call of a wrapped name, class 2 | W2 |
| `onTurn → record` | `yield* Analytics` reads the key; the key's file binds `make`'s result; `make` is a wrapped def whose `return` is `Analytics.of({ record })`; `of` returns its argument (a shipped row); the object's member `record` is a wrapped name, so the def | S4, on S3 and W2 |
| `record → send` | `send(event)`: a call of a wrapped name | W2 |
| `send → hash` | a plain call | today |

## 6. What is counted, and how the site is drawn

A site resolved through a key is drawn with **the function that is known, and the engine's open answer beside it**: the picture the
layer already has for an open value ("it may hold more"). No new mark, no new kind of edge. The reason is rule 5 of
[01](01-the-idea.md) §4: another provider may be given at run time.

| Counter | Counts |
|---|---|
| `key_read` | a read that found a bound value |
| `key_read_unbound` | a read of a key whose file binds nothing |
| `key_not_a_name` | a `key(P)` whose `P` is not a name of one declaration |
| `key_binds_elsewhere` | (only in `stubs check`, not per request) keys with no bind in their own file and one in another: the size of what rule (a) leaves out |

Whether a site that is "known, and open" should **look** different from a site that is plainly unresolved is a question for the
product, not for this plan: the graph carries both facts already.

## 7. Fixtures

`key-bind-read` (a class key, a program bound, read by `yield*`) · `key-bind-object` (`succeed`-like: an object literal) ·
`key-bind-curried` · `key-context-default` (`createContext`-like: the default) · `key-two-binds` (two in the key's file: both, open) ·
`key-bind-elsewhere` (bound only in another file: unresolved, counted) · `key-bind-in-test` (a test file binds a mock: the edge does
not change) · `key-unbound` · `key-not-a-name` (`Layer.effect(pick(), make)`) · `key-library-service` (unchanged) ·
`key-open` (the site keeps its open answer) · the Effect probe's `onTurn`, with the real `effect` types (run by hand, not in CI).

## 8. Steps, and what must be designed first

| # | Do | Proof |
|---|---|---|
| 0 | (owner) Q-ST1. (supervisor) this file completed from spike 4 and S3 as built; the rows of §7 in `policy.md` | the decision row |
| 1 | binds recorded while a file's table is built | a table snapshot |
| 2 | `bound(key)`, kept per key; reads through a `[[function]]` row | `key-bind-object`, `key-context-default`, `key-unbound` |
| 3 | reads through a `[[type]]` row at `yield*` | `key-bind-read`, `key-bind-curried` |
| 4 | the open answer and the counters | `key-open`, `key-two-binds`, `key-bind-elsewhere`, `key-bind-in-test` |
| 5 | the Effect probe; T3 with Effect linked; V-NOC | `onTurn → record`; `key_read` against spike 5's `key-read` ground; the cost |
| 6 | (supervisor) docs; the tag notes | reviewed |

## 9. What this does not do

- It does not list the implementations of an interface (Q-TC5's answer stands).
- It does not read a bind outside the key's file under rule (a), and never one in a test.
- It does not model the library's run time: scopes, layers merged into layers, a provider replaced half-way.
- It does not resolve an interface that is not behind a key: a plain parameter typed `Writer` is the layer's contexts, as today.

Next: [10 step S5](10-s5-users-python-core.md)
