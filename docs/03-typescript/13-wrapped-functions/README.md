# 03.13 Wrapped functions: code the TypeScript analyzer cannot point at

Found on 2026-12-02 while filming V-NOC 0.5.0 on T3 Code: 11 of the 13 functions on one path were not in V-NOC's tree. This folder says
what the gap is, why it is there, what it touches, and how it can be fixed. **Nothing here is built.** Every number was measured on
2026-12-03 and says how; every claim that was read and not run says so.

```
wrapped functions
├── 1. the problem ─────────── what you see on T3 Code, and the same code in Python ──── 01-the-problem.md
├── 2. how it works today ──── the four stages, and the rule at each one that drops it ─ 02-how-it-works-today.md
├── 3. the patterns ────────── what people write, counted on four codebases ──────────── 03-the-patterns.md
├── 4. what is affected ────── everything a fix touches, inside and outside this repo ── 04-what-is-affected.md
├── 5. the options ─────────── several fixes for each of the four layers ─────────────── 05-the-options.md
├── 6. what I recommend ────── one design, the steps, the decisions that are yours ───── 06-recommendation.md
└── the steps, written to be built
      ├── W0  measure, two spikes ──── what the first rule names; two questions to the engine ── 07-w0-measure-and-spikes.md
      ├── W1  the outline ──────────── the rule, the code places, the fixtures, the proof ────── 08-w1-the-outline.md
      ├── W1b who owns the calls ───── the hand-over, the policy rows, the proof, the tag ────── 09-w1b-ownership.md
      └── W1c a member written in place ─ `run: wrap(fn)` and `return { load: () => … }`: not decided ─ 10-w1c-members-written-in-place.md
```

Read 01 to 06 in order for the picture. 07 to 09 are the working files: each says what changes, how it is tested, and what is
measured. **W2 and W3 continue in [`14-stubs/`](../14-stubs/README.md)** (2026-12-05, D82): W2 is its file 07, and W3 (services) is its
step S4, redesigned. W4 has no working file yet. **W1c** ([10](10-w1c-members-written-in-place.md), 2026-12-06) is a proposal that
waits for the owner: it answers the stubs plan's Q-ST5, and asks that `typescript-v0.5.0` wait for it.

## The whole picture on one screen

Modern TypeScript often writes a function **inside a call**:

```ts
const record = Effect.fn("record")(function* (event: string) { … });    // Effect
const Fwd    = forwardRef((props, ref) => { … });                       // React
const GET    = withAuth(async (req) => { … });                          // a web handler
```

Python writes the same idea with a decorator, on a function that keeps its name:

```python
@with_auth
async def get(req): ...
```

Our Python analyzer sees `def get` and calls it `get`. Our TypeScript analyzer sees a variable `GET` whose value is "whatever
`withAuth(...)` returned", and an **unnamed** function passed as an argument. An unnamed function is not a definition in our rules. So:

```
one wrapped function
├── it is not in the outline ───────── no node in V-NOC's tree, no marker, no tour stop          layer 1: naming
├── its calls are drawn under the file ─ flat, mixed with every other wrapped function's calls   layer 1: ownership
├── a call of its name stops ───────── `record("x")` is drawn as a library leaf, `Effect.fn()()` layer 2: links by name
├── a value that runs without a call ── `yield* program`: no edge at all                         layer 3: running a value
└── a call through a service ────────── `analytics.record("x")`: unresolved                      layer 4: services
```

The four layers are four different problems. The film is blocked by layer 1 only. A tree that is useful on Effect code needs all four.

## The numbers that matter

Measured on T3 Code's server (`apps/server`, 888 files, tests left out; [03](03-the-patterns.md) says how):

| | |
|---|---|
| functions written | 27,666 |
| of them, definitions by today's rule | about 7,000 (25%) |
| written inside `Effect.fn(…)` or `Effect.gen(…)` and held by a name | about 3,500 |
| of those, at the top of a file (the rest are inside another wrapped function) | about 1,000 |
| today's function definitions that sit inside a wrapped function | 1,621 of 6,210 |

On V-NOC's own frontend and on vscode the same shapes are rare. So this is a gap of one **style**, and that style is growing.

## Words used in this folder

| Word | Meaning | In Python |
|---|---|---|
| **def** (definition) | a function, method or class the analyzer knows by name: a node in V-NOC's tree, a place for a marker | a `def` or `class` |
| **outline** | the list of defs of one file, made from the text alone, with no type checker (`typescript-syntax`) | the same |
| **qualname** | the name of a def inside its file: `C.m`, `outer.<locals>.inner`. Stored in users' files, so it is frozen (rule 10) | `__qualname__` |
| **anonymous function** | a function with no name of its own: `() => …`, `function () {…}`, `function* () {…}` | a `lambda` |
| **arrow** | `(x) => …`, the short way to write a function | a `lambda` that may have a body |
| **generator function** | `function* () {…}`: a function that can pause at `yield` | a function with `yield` |
| **wrapper** | a function that takes a function and gives something back: `forwardRef`, `memo`, `withAuth`, `Effect.fn("x")` | a decorator |
| **binding** | a name and what it is bound to: `const record = …` binds `record` | an assignment |
| **callback** | a function passed to another function, to be called by it: the arrow in `xs.map((x) => …)` | the same |
| **engine** | tsrs, the type checker we sit on. "Follow the engine" means we take its answer | ty |
| **call hierarchy** | the editor feature "who calls this, what does this call". Our def rule copied its rule | — |
| **hand-over** (passed edge) | a def given to someone instead of called: `onClick={handleClose}`. Drawn as `[Passed]` (D22) | passing a function as an argument |
| **module def** | a file's own top-level code, as an entry of its own (D32) | the module body |
| **Effect** | a library where a piece of work is a **value** that describes what to do, and runs later | a coroutine object not yet awaited |
| **program** | in this folder: an Effect value held by a name, `const load = Effect.gen(function* () {…})` | `load = make_coroutine()` |
| **service** | in Effect: an interface asked for by a tag, `yield* Analytics`. Who implements it is decided elsewhere | dependency injection, a `Protocol` |
| **layer** | in Effect: the place that says which implementation a service gets, `Layer.effect(Analytics, make)` | the wiring of a DI container |

## Status and what is yours to decide

| | |
|---|---|
| built | W1 and W1b (the outline names a wrapped function; its calls are its own), not tagged: [`languages/typescript/engine/14-wrapped.md`](../../../languages/typescript/engine/14-wrapped.md). Still owed before the tag: Python fills `wrappers`, the tag notes |
| measured | the shapes on four codebases; our analyzer on a small Effect program with Effect's real types; for W1c, where a function held by an object's property sits, on five codebases |
| read, not run | the engine's own outline names callbacks; the engine has "go to implementations" |
| yours | of the seven questions of [06](06-recommendation.md) §4, Q-WF5 is still open (asked in [`14-stubs/11`](../14-stubs/11-steps-and-decisions.md) §3). New on 2026-12-06: Q-WF8, Q-WF9 and Q-WF10 in [10](10-w1c-members-written-in-place.md) §14 |
