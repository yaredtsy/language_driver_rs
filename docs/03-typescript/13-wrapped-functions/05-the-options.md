# 03.13.5 The options

```
four layers, each with its own choices
├── 1. naming ──────────────── which wrapped functions become defs ──────── N1 … N5
├── 2. names inside ────────── what happens to defs written inside one ──── S1 · S2
├── 3. links by name ───────── does `record("x")` reach `record` ────────── L1 … L4
├── 4. running a value ─────── does `yield* loadId` reach `loadId` ──────── R1 · R2
├── 5. services ────────────── does `analytics.record("x")` reach it ────── V1 … V4
└── 6. what each mix gives on the small program of 01
```

The layers are independent enough to choose one at a time, and they are in the order they can be built. Layer 1 unblocks the film.
Each later layer makes the tree say more.

**None of these is a patch on one library.** No option below writes the word `Effect` or `forwardRef` in the analyzer, except V3,
which is listed to be complete.

## 1. Naming: which wrapped functions become defs

### 1.1 What every option shares

A wrapped function gets **the name of the binding that holds its call**:

```
const record = Effect.fn("Analytics.record")(function* (event) { … });
      ──────                                 ───────────────────────
      the name                               the def's body, its parameters
└──────────────────── the def's range: the whole statement, as for `const f = () => {}` ─────────────────────┘
```

Three words for the shape, used below:

| Word | Meaning | Example |
|---|---|---|
| **holder** | what the name belongs to: a `const`, a class property, a property of a const's object literal (where D21 already names arrows) | `const record = …` |
| **spine** | the calls you pass through going from the holder down to the function: the call itself, a call of its result (curried), a `.method(…)` on its result | `Effect.fn("x")(f)` · `Effect.gen(f).pipe(…)` · `Command.make("x").pipe(…)` |
| **direct argument** | the function is an argument of a call on the spine, not of a call inside an argument | in `a.pipe(Effect.map((x) => …))` the arrow is **not** direct: it belongs to `Effect.map`, which is an argument |

Every option requires: one holder with a plain identifier name; exactly one anonymous function as a direct argument on the spine (two
functions, as in `match(onOk, onErr)`, name nothing).

### 1.2 The five options

| | Rule | Good | Bad |
|---|---|---|---|
| **N1** top of the file | 1.1, and the holder is at the top of a file or is a class property. The film session's proposal | small; few wrong names | misses 3 of 4 on T3's server: `record` is inside `make` (§1.3). On vscode the top-level cases are mostly not functions (`new Lazy(() => …)`) |
| **N2** three filters, anywhere | 1.1 wherever `const f = () => {}` is a def today (so inside functions too), **and** (a) no `await` / `yield` between the holder and the call, (b) the callee's first name is imported or declared at the top of the file, (c) the function has a call, a `new`, JSX or an `await` / `yield` inside it | on T3's server it keeps the `Effect.fn` and `Effect.gen` functions (about 3,450 of the 3,762 it names) and drops `.map` / `.filter` / selectors everywhere; text only; no library named | still names some things that are not "the function": `lazy(() => import(…))`, `create((set) => …)`. They are named computations, not wrong code, but the name misleads (§1.4) |
| **N3** a list from the caller | 1.1, and the callee is in a list the driver passes in (`Effect.fn`, `forwardRef`, `withAuth`, …), like the marker label is a parameter | exact; the user controls it | the same file gives different names under different lists, and names are stored: changing the list orphans docs. Every new library needs a list. Close to the table D65 postponed |
| **N4** ask the type checker | 1.1, and the checker says the holder's type can be called | no list; drops `arr.map` exactly | the outline would need the checker: slow, different answers with and without `node_modules`, and the fast crate must not compile the checker (CLAUDE.md "Commands"). And it is still wrong for `lazy` and `create`, whose results can be called |
| **N5** name every callback | every anonymous function is a def, named after its callee: `Effect.fn("x") callback`, `map() callback`, as the engine's document outline does (`tsrs_ls/src/symbols.rs:676`) | complete; follows the engine; no judgement | T3's server goes from 7,000 defs to 27,000; names depend on position, so they move when code moves; a tree full of `map() callback` |

**Why (a), (b), (c) in N2, each in one line.**

| Filter | Drops | Why it is a real difference, not a guess |
|---|---|---|
| (a) no `await` / `yield` between | `const rows = yield* Effect.forEach(items, (i) => …)` · `const x = await run(async () => …)` | the name then holds what **running** the call gave, not the thing the call made |
| (b) the callee's first name is imported or declared at the top | `runs.filter(…)` · `projection.runs.find(…)` · `setTimeout(…)` · `Array.from(…)` | a method of a local value is a helper call on data; an imported or top-level name is a building block the author chose. Read from the file's own `import` lines, so no type checker |
| (c) the function has a call in it | `useStore((s) => s.tasks)` | a function that calls nothing has nothing to draw in a call tree, and a field picker is not worth a marker |

### 1.3 What each option names (measured)

Functions that would become defs. "1.1" is the shared shape with no filter. Tests left out.

| | T3 server | T3 web | V-NOC | vscode |
|---|---|---|---|---|
| defs today (functions, methods) | about 7,000 | about 11,000 | about 975 | about 106,000 |
| 1.1, no filter | 5,846 | 2,797 | 515 | 10,050 |
| + (a) | 5,419 | 2,699 | 513 | 9,658 |
| + (b) | 3,922 | 1,129 | 445 | 2,112 |
| + (c) = **N2** | **3,762** | **739** | **176** | **1,691** |
| of the `+ (b)` row, those at the top of a file or in a class property (what N1 can reach) | 995 | 228 | 14 | 330 |

What N2 keeps, by callee:

| Codebase | Kept |
|---|---|
| T3 server | `Effect.fn(…)` 2,543 · `Effect.gen` 464 · `Effect.fnUntraced` 445 · then small: `Effect.suspend` 49, `Effect.sync`, `McpToolAccess.*` |
| T3 web | `useStableCallback` · `useEffectEvent` · `Atom.family` · `Atom.make` · `Effect.fn(…)` · `lazy` 33 · `create` |
| V-NOC | `useCallback` · `useMemo` · `forwardRef` · `useEffectEvent` · `lazy` 2 · `create` |
| vscode | `derived` 781 · `observableFromEvent` · `toDisposable` · `Event.map` · `autorun` |

What N2 drops: `.find` / `.filter` / `.map` on a value (several thousand), `setTimeout`, `.then` / `.catch`, and the store selectors.

**Starting narrower (added 2026-12-04, after a review).** A def can be added in a later release and nothing stored breaks; a def taken
away leaves its marker and its docs with no owner. So the first rule should name less, not more. Two ways to narrow N2 were measured:

| N2, and … | T3 server | T3 web | V-NOC | vscode | Drops | Also drops |
|---|---|---|---|---|---|---|
| the function is the **only** argument of its call | 3,443 | 657 | 29 | 575 | `Effect.forEach(items, f)`, `Effect.map(x, f)`, `Ref.modify(ref, f)` | 219 `Effect.fn` functions on T3's server, written `Effect.fn("x")(function* …, Effect.mapError(…))`; every `useCallback(f, [deps])` (86 of V-NOC's 176) |
| **(d)** the function is the **first** argument of its call | 3,673 | 666 | 176 | 605 | the same data-first calls: 89 on T3's server, 73 on T3 web | `derived(this, (reader) => …)` on vscode (528), where an owner comes first; `derived((reader) => …)` (253) stays |

Why (d) is a real difference: a wrapper is a call *about the function*, so the function comes first and what follows adjusts it
(`useCallback(f, deps)`, `Effect.fn(…)(f, …pipes)`). An operator is a call *about data*, so the data comes first and the function
comes last (`Effect.forEach(items, f)`). "Only argument" cannot tell these apart: it reads the adjusting arguments as data.

Neither one removes `lazy(() => import(…))`, `create((set) => …)`, or a store selector with a call in it
(`useComposerDraftStore((s) => s.find(…))`, 33 on T3 web). No rule about argument positions can.

One more gap found on the way: of the 3,279 `Effect.fn` calls on T3's server, 132 have a second function after the body
(`Effect.fn("x")(function* …, (effect) => effect.pipe(…))`). The shared shape of §1.1 ("exactly one anonymous function") names none of
them. W0 should list them.

These counts come from a script that imitates the rule. The first step of the fix measures again with the real outline
([06](06-recommendation.md) §3, step W0).

### 1.4 The name, the kind, and one honest fact

- **The name** is the holder's: `record`, `Fwd`, `make`. Not the string in `Effect.fn("Analytics.record")`: that is one library's habit.
- **The kind** is `Function`, or `Method` for a class property, as for a held arrow today.
- **`lazy(() => import("./Page"))` gives a def named `Page` whose body is the loader.** No text rule can know that. So I would not
  hide it; I would say it:

### 1.5 One new fact on a def: what wraps it

```rust
// core/analyzer-core/src/outline.rs, one optional field (Def is #[non_exhaustive], so adding it breaks nobody)
/// The text of the callee this function is an argument of, when a binding's call names it: `Effect.fn`, `forwardRef`, `lazy`.
pub wrapped_by: Option<String>,
```

The analyzer reports a fact about the code ("this function is the argument of `lazy`"). What to do with it is the reader's choice:
V-NOC can show `Page (lazy)`, group by wrapper, or hide the wrappers a user does not care about. **The policy about libraries then
lives outside the analyzer, and the names never depend on it**, which is what N3 gets wrong.

> **Why this is the architectural point.** Every "which libraries count" question so far (D65, Q-TC2) was hard because the answer had
> to be compiled into the analyzer and frozen. A fact on the def moves that choice to where it can change without renaming anything.

Core gets a field used by one language. Rule 5 asks for two: Python can fill it with a decorator's name the same day (it has the
decorator list in hand), which also makes Python's decorated defs visible as such. To confirm with you (Q-WF3).

### 1.6 What stays out, whatever is chosen

- **A composition** (pattern C): `export const identity = loadId.pipe(Effect.map(…))`. No function is the value. A later option, not
  in this plan: a def kind for "a named value made by a call", with no body of its own and its hand-overs as its calls. It needs its
  own decision, because it makes a def of something that is not a function.
- **A statement**: `app.get("/", (c) => …)`. No holder, so no name. The engine's way (N5) is the only one that names it.
- **`let` and `var`**: as today, the name is not stable.

## 2. Names inside a wrapped function

`enqueueBufferedEvent` is written inside `make`. Today its qualname is `enqueueBufferedEvent`. Once `make` is a def:

| | Rule | Good | Bad |
|---|---|---|---|
| **S1** names stay | a wrapped function adds nothing to the names inside it, exactly as today. The **tree** is still right: `Def.parent` says `make` is the parent, only the qualname stays short. Defs that are new (`send`, `record`) follow the same rule, so they are `send` and `record` | rule 10 holds as written; nothing stored moves; the sentence in `qualnames.md` ("an anonymous function adds nothing") stays true | two services in one file both have a `record` named `record` (told apart by occurrence and marker, as getters and setters are today). `const f = () => {…}` and `const f = wrap(() => {…})` name their insides differently |
| **S2** a scope opens | a wrapped function is a function: `make.<locals>.enqueueBufferedEvent`, `make.<locals>.record` | one rule for every function; unique names in a service file | changes stored names: 1,621 defs on T3's server, 16 on V-NOC ([04](04-what-is-affected.md) §1.1). Needs a way to carry the old name (`former_qualname` on the def, so V-NOC can re-key once) and your yes to amend rule 10 |

S1 is possible because a def's place in the tree (`parent`) and its name (`qualname`) are two fields. Today they always agree; S1 lets
them differ for this one case.

**Corrected 2026-12-04.** The code already has this case: an arrow held by a property of a `const` literal (D21, `property_arrow`)
is a def that opens no scope, and it keeps the **parent** of what is inside it as well as the name. W1 follows that precedent
([08](08-w1-the-outline.md) §2): `parent` stays, and the call tree is right through the hand-over. Pointing `parent` at the wrapped def
is a later option that changes nothing stored.

## 3. Links by name: does `record("x")` reach `record`?

With layer 1 alone, `record` is a def, and a call of its name is still a library leaf: the checker says the callee is "what
`Effect.fn(…)(…)` returned".

| | Rule | Good | Bad |
|---|---|---|---|
| **L1** nothing | the leaf stays, `Effect.fn()()` | no claim | the tree from `start` still reaches nothing |
| **L2** Python's rule, as it is | a call whose callee is the name of a wrapped def reaches that def, "whatever the wrapper returns" (`interp/walk.rs:351`) | simple; the precedent is built and tested | wrong for `Page()` (`lazy`) and `useStore()` (`create`): the name is not the function. Python's syntax guards it (a decorator); ours does not |
| **L3** Python's rule, with evidence | as L2, when the checker shows the wrapper **kept the signature**: the name can be called with the wrapped function's parameters. Otherwise the leaf stays | `Effect.fn`, `withAuth`, `useCallback`, `debounce`, `memo` link; `lazy` (no parameters against props) and `create` (`set, get` against a selector) do not. No table: it is the route D65 named for later ("read it from the checker") | needs a spike: can tsrs give both parameter lists in a form we can compare, and what does `forwardRef` (`props, ref` against `props`) need. A JSX use (`<Fwd />`) needs its own evidence: the name is a component and the function returns JSX |
| **L4** wait for TC6 | return values tell that `withAuth(f)` returns a closure calling `f` | exact, for a wrapper written in the project | nothing for a library wrapper, which is most of them |

L3 and L4 do not exclude each other: L3 for library wrappers, TC6 for the project's own.

Python's second half applies to L3 as it stands: arguments are passed into the def's parameters (and so into its context key) only
when the signature is kept. That is the same evidence, used twice.

**Where L3's evidence is read, and what it decides (added 2026-12-04, after a review).** Comparing the two parameter lists after the
fact is the weak form: two functions with no parameters always "match". `const stop = watchEffect(() => { … })` gives a `stop` that
takes nothing, and calling `stop()` does not run the arrow. The strong form is on the **wrapper's own declaration**: does its result
reuse a type parameter of the function it was given?

| Class | The wrapper's declaration | Examples | I would draw |
|---|---|---|---|
| 1. the function's type comes back | `<T>(f: T): T` | `useCallback`, an identity `memo` | a normal edge. A probe on 2026-12-03 with an identity-typed `memo` already got `Memo()` resolved to the def `Memo`; how the engine does it is **not checked** |
| 2. the function's parameter list comes back | `(body: (...args: Args) => …): (...args: Args) => …` | `Effect.fn` (read in `effect` 4.2.0, `Effect.d.ts`: both lists are the one type parameter `Args`), `debounce`, `forwardRef` (its `P`) | an edge with the basis `Type` ("the answer depends on a type"), which exists in core. Not a new mark |
| 3. the lists only happen to agree | any other declaration | `watchEffect`, a zero-parameter handle | no edge; the leaf stays, and it is counted |

Only `Effect.fn`'s declaration was read. The other examples are from knowing the libraries.

So the evidence picks how the link is drawn, and no new basis is needed in `core/`. On T3's server class 2 is nearly all of it (the
3,788 calls of an `Effect.fn` name), which is why it should not get a warning mark of its own: a mark on every edge says nothing.
Whether tsrs can show a declaration's type parameters at a call is the spike of W0.

## 4. Running a value: does `yield* loadId` reach `loadId`?

`loadId` is a program (pattern B): once it is a def it has a body, and nobody *calls* it.

| | Rule | Good | Bad |
|---|---|---|---|
| **R1** hand-overs only | nothing new. The def is reached where it is **written** (the file, or `make`, hands it over: [04](04-what-is-affected.md) §1.2), and where its name is an **argument** (`Layer.effect(Analytics, make)`, `Effect.runPromise(program)`, `{ record, flush }`): D22 draws those today for any def `[check: for a wrapped def]` | no new rule; the file's tree becomes a real tree | `yield* loadId` and `loadId.pipe(…)` draw nothing, so a function that runs a program does not show it |
| **R2** `yield*` of a def's name runs it | `yield* loadId`, where `loadId` names a wrapped def with no parameters, is a site that reaches it | it is JavaScript's own meaning: `yield*` runs the thing it is given. Not a fact about Effect | a new kind of site (today: calls, `new`, JSX, accessors, decorators). `policy.md` rows, coverage scan. A receiver (`loadId.pipe(…)`) would be a hand-over, by extending D22's positions |

## 5. Services: does `analytics.record("x")` reach `record`?

The user holds an interface. The implementation is an object built in `make` and wired by a layer.

| | Rule | Good | Bad |
|---|---|---|---|
| **V1** nothing | `Unresolved(function_typed_value)`, as today | honest | about 6,400 sites on T3's server stop here (library services included) |
| **V2** implementations by type | for a member call on a value whose type is declared in the project: the project functions that are **given as that member** somewhere (`Analytics.of({ record, flush })`: the object is checked against the service's shape, so its `record` is an implementation). Drawn as *possible*, like a call through an interface. The engine has "go to implementations" (`tsrs_ls/src/findallreferences.rs:1377`) | no library named; it is the "show implementations" step the plan already lists ([`../../02-tree-rules/03-the-seam.md`](../../02-tree-rules/03-the-seam.md) §7); also answers plain interfaces and abstract classes | **not tried**: does the engine list a property of an object literal as an implementation, and what does it cost on 900 files. Several implementations (a real one, a test one) are all drawn. May need a mark on the edge |
| **V3** a model of the library | a data file says "`Layer.effect(tag, x)` binds `x` to `tag`; `yield* tag` gives it" | exact for Effect | the analyzer learns a library after all, version by version (Effect 3 `Context.Tag`, Effect 4 `Context.Service`). D65 said not now |
| **V4** follow the value | the context layer carries the object from `make` through the layer to the user | exact | means modelling Effect's runtime inside the layer. Out of proportion |

**How many implementations a service has (added 2026-12-04, after a review).** Counted on T3's server by matching text (the places
that give a service an object: `X.of(…)`, `Layer.succeed(X, …)`, `Layer.mock(X, …)`, `provideService(X, …)`), so read them as sizes:

| Of 239 services | Tests left out | Tests counted |
|---|---|---|
| exactly one place gives it an object | 140 | 29 |
| two or more | 71 | 182 |
| none found (built another way) | 28 | 28 |

188 of the 239 have a test double. So a rule that depends on "exactly one implementation" depends on what a test file is, and the
analyzer has no such notion (a folder name is a project's habit, not a fact of the language). It would also make an edge appear and
disappear in one file when somebody adds a mock in another. V2 as written draws every implementation with the same mark, one or five,
and the site stays counted as open. It is a stated exception to "never guess" (the next after D28 and D56), and its decision row must
say so.

## 6. What each mix gives on the small program

The real path is `start → onTurn → record → send → hash` ([01](01-the-problem.md) §3).

| Built | Outline | Tree of the file `store.ts` | Tree of `start` |
|---|---|---|---|
| today | 4 of 12 | flat: `readFile`, `hash`, `hash` | 4 library leaves |
| layer 1 (N2, S1) | 10 of 12: not `identity` and `layer`, which are values made by a call with no function of their own (§1.6) | `loadId`, `make → send, flush, record`, each with its own calls under it | 4 library leaves |
| + L3 | the same | also `flush → send → hash` and `record → send → hash` | `start → onTurn`, which stops at `analytics.record` |
| + R2 | the same | nothing more on this program: its programs are used through `.pipe` and through a service | the same |
| + V2 | the same | the same | `start → onTurn → record (possible) → send → hash` |

This table is worked out by hand from the rules, not run: nothing is built.

So the film needs layer 1. The path of the film, drawn as a tree, needs L3 and V2 as well.

Next: [06 what I recommend](06-recommendation.md)
