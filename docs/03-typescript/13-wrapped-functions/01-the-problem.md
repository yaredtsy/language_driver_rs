# 03.13.1 The problem

```
the problem
├── 1. what the film session saw
├── 2. one real file of T3 Code
├── 3. a small program, run through our analyzer
├── 4. the same program in Python
└── 5. so what exactly is missing
```

## 1. What the film session saw

V-NOC 0.5.0 was pointed at T3 Code. The tour needed to stop on 13 functions of the analytics path. 11 were not in the tree. Its
10-line reproduction, which I ran again with our own CLI and got the same answer:

| Code | A def today? |
|---|---|
| `function f() {}` · `const f = () => {}` | yes |
| `const Memo = memo(function Memo() {…})` | yes: the inner function has its own name |
| `const x = Effect.fn("x")(function* () {…})` | **no** |
| `const prog = Effect.gen(function* () {…})` | **no** |
| `const h = withAuth(async (req) => {…})` | **no** |
| `const Fwd = forwardRef((props, ref) => {…})` | **no** |
| `const items = arr.map((x) => {…})` | no, and it should stay no |

This is **not a bug**. `languages/typescript/docs/qualnames.md` lists "an anonymous function passed as an argument" under "What is not
a def" since `typescript-v0.1.0`. It was found before, on V-NOC itself, on 2026-11-13: 116 call sites inside `forwardRef` components,
and "`TreeView` is not a def at all" ([`../09-module-def.md`](../09-module-def.md) §1). The answer then was the module def (D32): the
calls are drawn under the file, so no call is lost. On V-NOC that was enough. On T3 Code it is not.

## 2. One real file of T3 Code

`apps/server/src/telemetry/AnalyticsService.ts`, 419 lines (T3 Code at `450925de`, 2026-12-03). Its shape, shortened:

```ts
export class AnalyticsService extends Context.Service<AnalyticsService, {
  readonly record: (event: string, …) => Effect.Effect<boolean>;
  readonly flush: Effect.Effect<void>;
  readonly recordOwners: (…) => Effect.Effect<void>;
}>()("t3/telemetry/AnalyticsService") {}                  // the service: an interface, no code

export const make = Effect.gen(function* () {             // builds the implementation
  const httpClient = yield* HttpClient.HttpClient;        // asks for another service
  const enqueueBufferedEvent = (event) => { … };          // a plain arrow
  const sendBatch = Effect.fn("AnalyticsService.sendBatch")(function* (…) { … });
  const flush = Effect.gen(function* () { … });
  const record = Effect.fn("AnalyticsService.record")(function* (…) { … });
  const recordOwners = Effect.fn(…)(function* (…) { … });
  return AnalyticsService.of({ record, flush, recordOwners });
});

export const layer = Layer.effect(AnalyticsService, make); // wires it
```

What our outline gives for this file (`typescript-cli outline`, run):

```
Function retryDelayMs
Function wslDistroFamily
Class    AnalyticsService            (no members: its body is empty)
Function serverOsFromNodePlatform
Function enqueueBufferedEvent        ← written at line 203, inside `make`, named as if it were at the top of the file
```

Missing: `make`, `sendBatch`, `flush`, `flushWhenDue`, `record`, `recordOwners`, `layer`. Those seven are the file. The neighbour file
`Identify.ts` loses `upsertAnonymousId`, `getTelemetryIdentity` and `getServerOwners` the same way.

Two things to notice, they come back in every later file:

- **`sendBatch` is inside `make`.** Most of the wrapped functions of this codebase are not at the top of a file. They are inside
  another wrapped function. A fix for "the top of the file only" would find `make` and still miss `record`.
- **`enqueueBufferedEvent` is named as a top-level function.** An anonymous function adds nothing to the names inside it, so a def
  inside `make` is named as if `make` were not there. That is today's rule, and those names are stored.

## 3. A small program, run through our analyzer

I wrote 60 lines in the same style (my own code, Effect 4.2.0 installed, the version T3 Code uses) and ran a build of branch `ts-cost`
on it, so the type checker saw Effect's real types.

```ts
// store.ts
export function hash(id: string) { return id.toUpperCase(); }
const readFile = (path: string) => Effect.sync(() => "id-from-" + path);
const loadId = Effect.gen(function* () { const raw = yield* readFile("/state/id"); return hash(raw); });
export const identity = loadId.pipe(Effect.map((id) => ({ id })));
export class Analytics extends Context.Service<Analytics, { record: …; flush: … }>()("probe/Analytics") {}
export const make = Effect.gen(function* () {
  const who = yield* identity;
  const send   = Effect.fn("Analytics.send")(function* (event: string) { yield* Effect.log(hash(who.id + event)); return true; });
  const flush  = Effect.gen(function* () { yield* send("flush"); });
  const record = Effect.fn("Analytics.record")(function* (event: string) { return yield* send(event); });
  return Analytics.of({ record, flush });
});
export const layer = Layer.effect(Analytics, make);

// main.ts
export const onTurn = Effect.fn("onTurn")(function* (thread: string) {
  const analytics = yield* Analytics;
  yield* analytics.record("turn:" + thread);
  yield* analytics.flush;
});
export function start() { return Effect.runPromise(onTurn("t1").pipe(Effect.provide(layer))); }
```

What really happens when `start` runs: `start → onTurn → record → send → hash`.

What our analyzer answers (run, not read):

| Asked | Answer |
|---|---|
| outline of `store.ts` | `hash`, `readFile`, `Analytics`. Not `loadId`, `identity`, `make`, `send`, `flush`, `record`, `layer` |
| outline of `main.ts` | `start`. Not `onTurn` |
| the tree of `start` | four library leaves: `Effect.runPromise`, `Effect.fn()()`, `pipe`, `Effect.provide`. **No project function at all** |
| `onTurn("t1")` in `start` | a library leaf named `Effect.fn()()`: "a function a library made" (D56). The tree stops there |
| `send("flush")`, `send(event)` | the same library leaf |
| `analytics.record(…)` | `Unresolved(function_typed_value)` |
| `yield* analytics.flush`, `yield* identity` | no edge: it is not a call |
| the tree of the file `store.ts` | `readFile`, `hash`, `hash`: every call of every wrapped function, flat, under the file |

So no call is lost (they are all under the file), and yet the tree says nothing a reader can use: from `start` you reach nothing, and
from the file you get one flat list.

## 4. The same program in Python

You know this side, so it is the fastest way to see what is missing.

```python
@traced("Analytics.record")          # TypeScript: const record = Effect.fn("Analytics.record")(function* (event) { … })
def record(event): ...
```

| Question | Python (built, in `languages/python`) | TypeScript today |
|---|---|---|
| is the wrapped function a def? | yes: `def f`, "decorated or not" (`languages/python/docs/qualnames.md`) | no |
| how is it named? | by its own name, `record` | it has none |
| what does a call of `record(…)` reach? | the def: "a name bound by a decorated `def` is that def, whatever the decorator returns" (`interp/walk.rs:351`) | a library leaf |
| are the arguments passed into its parameters? | only when the decorator keeps the signature: a project decorator, or one of a short list (`functools.wraps`, `lru_cache`, …: `sem/mod.rs:37`, `interp/bind.rs:220`) | — |

Python had an easy start: the decorator syntax is the author saying "this is still the function `record`". TypeScript has no
decorators for functions, so people write the wrapper as a call around an anonymous function. **The author means the same thing; the
syntax does not say it.** And the same syntax is also used for things that are not that at all:

```ts
const items = arr.map((x) => x * 2);          // items is an array, the arrow is a helper
const tasks = useStore((s) => s.tasks);       // tasks is data, the arrow picks a field
const Page  = lazy(() => import("./Page"));   // Page is a component, the arrow only loads it
```

That is the hard part of the whole topic, and [05](05-the-options.md) §1 is about it.

## 5. So what exactly is missing

```
missing
├── a name for a function written inside a call ──── the outline                     layer 1
├── an owner for its calls other than the file ───── who a call belongs to           layer 1
├── "calling the name calls the function" ────────── Python has it for decorators    layer 2
├── "a value can run without being called" ───────── Effect's programs, yield*       layer 3
└── "who implements this interface" ──────────────── Effect's services and layers    layer 4
```

Next: [02 how it works today](02-how-it-works-today.md)
