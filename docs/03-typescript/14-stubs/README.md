# 03.14 Stubs: telling the analyzer what a library does with a value

Written on 2026-12-05, after the owner stopped at question Q-WF6 of the wrapped-functions plan ("may a member call through a service
draw every implementation as *possible*?") and asked for an architecture instead of a search. **Nothing here is built.** Every number
says where it comes from, and every claim that was read and not run says so.

```
stubs
├── 1. the idea ────────────── why not the search; what a stub is; what it may never do ── 01-the-idea.md
├── 2. the conditions ──────── every library behaviour we know of, one by one, with ────── 02-the-conditions.md
│                              where it was seen and what would answer it
├── 3. the design ──────────── the file, the words, how a row finds its function, ──────── 03-the-design.md
│                              safety, where the code lives
├── the steps, written to be built
│     ├── S0  measure, five spikes ─── how much ground stubs cover, before anything ────── 04-s0-measure-and-spikes.md
│     │                                is fixed
│     ├── S1  the format, the parser ─ rows as data; no engine ─────────────────────────── 05-s1-the-format-and-the-parser.md
│     ├── S2  finding the function ─── a row → the library's declaration; two commands ─── 06-s2-finding-the-function.md
│     ├── W2  links by name ────────── `record()` reaches the def `record` (DONE) ──────── 07-w2-links-by-name.md
│     │                                user of rows
│     ├── S3  values through a call ── after TC6: `useMemo`, `Effect.gen`, `yield*` ────── 08-s3-values-through-a-library.md
│     ├── S4  keys ─────────────────── services, React context: this is W3 ─────────────── 09-s4-keys-and-services.md
│     └── S5  users, Python, core ──── the user's guide; Python's six rows; the move ───── 10-s5-users-python-core.md
└── the steps on one page, the decisions that are yours, what I did not check ──────────── 11-steps-and-decisions.md
```

Read 01, then 02, then 03 for the picture. 04 is the first thing to run. 05 to 10 are the working files; **08, 09 and 10 are outlines**
until S0 and TC6 have answered what they depend on, and each says so at its top.

## The whole picture on one screen

A library takes a value from the project and gives a value back. The analyzer never reads a library's code, so today every such value
is lost at the library's door:

```ts
const record = Effect.fn("record")(function* (e: string) { … });   // the library holds the function …
record("x");                                                        // … so this call is a library leaf

const make  = Effect.gen(function* () { …; return Analytics.of({ record }); });
const layer = Layer.effect(Analytics, make);                        // the library stores the object under a key …
const a = yield* Analytics;  a.record("x");                         // … and gives it back here: unresolved today
```

A **stub** is a small data file that says, for one library function, where the value goes:

```toml
[[function]]
module = "effect/Layer"
name   = "effect"
flow   = ["arg1.result -> key(arg0)"]     # what the program gives is bound to the key
```

With that sentence the layer can do what it already does everywhere else: follow the value (D36, D60). No search for implementations,
no list of "possible" targets.

```
where a row comes from                         who writes it
├── derived ── read from the function's own types: `<T>(f: T): T` says "returns its argument"    nobody
├── shipped ── a file per library, compiled into the analyzer (React, Effect, …)                 we do, each row with a fixture
└── user ───── a file in the user's project, for a library we do not ship                        the user
               one reader, one format, one order: user wins over shipped, shipped over derived
```

## What stubs are not

| | |
|---|---|
| not type stubs | a `.d.ts` or a `.pyi` says what **type** a function has. A stub here says where a **value** goes. The library's own types stay the only source of types |
| not a plugin | a stub is data. It cannot run, so a stub from a stranger's package is safe to load |
| not a rule about names | **a stub can add an edge, never a def.** What is a def is decided by the outline (W1, D76), because names are stored in users' files |
| not for project code | a function whose body is in the project is read, not described |

## Words used in this folder

| Word | Meaning |
|---|---|
| **stub** | a file of rows about one library |
| **row** | one library function (or type), and what it does with values |
| **place** | where a value is at a call: `arg0`, `return`, `this`. Steps go further in: `arg0.return` is what the function passed first gives when called |
| **flow** | "the value at this place is also at that place" |
| **wraps** | "the function at this place, when called, calls the function at that place with the same arguments" (a decorator that keeps the signature) |
| **keeps** | "the function does not change the object at this place" |
| **key** | a declaration that a library uses as a name for a stored value: an Effect service class, a React context |
| **bind / read** | a row that puts a value under a key; a row that takes it out |
| **derived row** | a row the analyzer reads from the function's declared types, with no file |
| **program** | a value that runs later and then gives a value: a promise, an Effect. `.result` is what it gives |
| **the layer** | TypeScript's context layer (`12-context-layer/`): the part of the analyzer that follows values |
| **the tripwire** | the layer's existing check: a function it draws at a site must fit the type the engine gives that site, or the site is marked and counted |

## Status and what is yours to decide

| | |
|---|---|
| built | **S1** (2026-12-08, branch `ts-stubs-s1`, `75d11cf`..`cff7620`): the format, its reader, `react.toml`, `--stubs`, `stubs check`; no row is used yet. **S2** (2026-12-10, same branch, `62611de`..`4260788`, 705 / 0 / 13): a row finds its function, `row_at`, the derived classes, `stubs check` loads the project, `stubs missing`; still no row is used. User's guide: [`languages/typescript/docs/stubs.md`](../../../languages/typescript/docs/stubs.md) |
| decided (D82) | no search for implementations; library behaviour is described by rows, shipped and user-written; data, TOML; a bad row is skipped and reported; the format is fixed only after S0 |
| measured so far | text counts on T3 Code and V-NOC ([02](02-the-conditions.md)); one probe of how the analyzer names a library function today ([03](03-the-design.md) §3) |
| yours | the questions of [11](11-steps-and-decisions.md) §3. The first one that blocks anything is Q-ST1 (what a key gives when nobody provided it), and it blocks only S4 |
