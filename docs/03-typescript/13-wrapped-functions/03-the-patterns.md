# 03.13.3 The patterns

```
functions written inside a call
├── 1. how this was counted
├── 2. where the functions of a codebase are ──── four codebases side by side
├── 3. the patterns, one by one
│     ├── A  the decorator-like wrapper ───────── Effect.fn · forwardRef · memo · withAuth · useCallback
│     ├── B  the program: a value that runs ───── Effect.gen · derived · Atom.make
│     ├── C  the composition: no body at all ──── a.pipe(Effect.map(f), …)
│     ├── D  the service and its layer ────────── Context.Service · Layer.effect · yield* Tag
│     ├── E  the builder chain ────────────────── create()(…) · Command.make(…).pipe(…) · router.get(…)
│     └── F  the plain callback ───────────────── arr.map · setTimeout · a store selector       (must stay unnamed)
├── 4. how one piece of Effect code reaches another
└── 5. what is coming
```

## 1. How this was counted

Three throwaway scripts that parse every `.ts` / `.tsx` file with the TypeScript compiler's own parser (syntax only, no types) and look
at what holds each function. Test files and test folders are left out, because `it("…", () => {…})` would drown everything else. The
scripts are not in git; [06](06-recommendation.md) §6 says what each one does, so the first step of the fix can redo the count with our
own outline.

| Codebase | What it is | Files | Functions written |
|---|---|---|---|
| T3 Code `apps/server` (`450925de`) | a server written in Effect 4 | 888 | 27,666 |
| T3 Code `apps/web` | a React app | 1,558 | 26,126 |
| V-NOC `src/frontend/src` | a React app | 383 | 2,601 |
| vscode `src` | classes and methods | 8,126 | 173,939 |

"Functions written" counts every function, arrow, method and generator with a body. It is syntax, so it is exact; what it cannot
say is what a function is *for*.

## 2. Where the functions of a codebase are

| A function is … | T3 server | T3 web | V-NOC | vscode |
|---|---|---|---|---|
| declared: `function f`, a method | 11.5% | 29.3% | 25.5% | 58.6% |
| held directly by a `const` or a class property: `const f = () => …` | 13.7% | 12.9% | 12.0% | 2.6% |
| **an argument of a call, and a `const` or class property holds the call** | **28.3%** | 12.6% | 21.8% | 7.5% |
| an argument of a call that is returned, a statement, or itself an argument | 33.4% | 24.0% | 17.3% | 24.3% |
| a property of an object literal, or an argument of a call that one holds | 12.4% | 7.5% | 11.8% | 6.1% |
| the rest (JSX attributes, closures returned, …) | 0.8% | 13.6% | 11.5% | 0.9% |

Read the bold row with care: on V-NOC and vscode it is mostly pattern F (`const x = arr.find(…)`, a store selector). On T3's server
it is mostly patterns A and B. The share alone does not tell them apart; §3 does.

The first two rows are today's defs (some object-literal properties are too, by D21): **25% on T3's server, against 61% on vscode.**

## 3. The patterns, one by one

### A. The decorator-like wrapper

```ts
const record = Effect.fn("Analytics.record")(function* (event: string) { … });   // Effect: a traced function
const Fwd    = forwardRef((props, ref) => <div ref={ref} />);                     // React
const onSave = useStableCallback(async () => { … });                              // a hook, inside a component
const GET    = withAuth(async (req) => { … });                                    // a project's own wrapper
```

The author means "`record` is this function, plus tracing". Python spells it `@traced("…") def record(event)`.

| Counted | T3 server | T3 web | V-NOC |
|---|---|---|---|
| `Effect.fn(…)(f)`, `Effect.fn(f)`, `Effect.fnUntraced(f)` held by a name | about 3,300 | 49 | 0 |
| … at the top of a file | 723 | 20 | — |
| … **inside another function** (mostly inside pattern B) | 1,949 | — | — |
| … as the value of an object property, `{ record: Effect.fn(…)(…) }` | 594 | 23 | — |
| React: `forwardRef`, `memo`, `useCallback`, `useStableCallback`, `useEffectEvent` | — | about 250 | about 100 |

Note the string: `Effect.fn("Analytics.record")`. The author gives the function a name **twice**, once for the variable and once for
the trace. Nothing in our outline reads either.

### B. The program: a value that runs

```ts
const loadId = Effect.gen(function* () { const raw = yield* readFile(path); return hash(raw); });
```

`loadId` is not a function. It is a value that *describes* work; the work happens when someone runs it with `yield* loadId`. In
Python terms it is closest to a coroutine object that nobody has awaited yet, or simply a function of no arguments.

| Counted | T3 server | T3 web | vscode |
|---|---|---|---|
| `Effect.gen(f)` held by a name | 464 | a few | — |
| `export default Effect.gen(f)` (database migrations) | 136 | — | — |
| `derived(…)`, `observableFromEvent(…)` (vscode's observables) held by a name | — | — | about 950 |
| `Atom.family(…)`, `Atom.make(…)` (state atoms) held by a name | — | 127 | — |

The last two rows are the same idea in other libraries: a **named computation**, written as a function inside a call. Signals, atoms
and observables are all this shape, and all are spreading.

A function that **returns** a program is fine today, and it is the most common shape of all:

```ts
const readFile = (path: string) => Effect.gen(function* () { … });   // `readFile` is a def; the generator's calls belong to it
```

About 650 of the `Effect.gen` generators in T3's server are written this way (and thousands more in its tests). They need nothing.

### C. The composition: no body at all

```ts
export const getTelemetryIdentity = upsertAnonymousId.pipe(
  Effect.map(hashTelemetryId),
  Effect.catch((error) => logTelemetryIdentityError(error).pipe(Effect.as(null))),
  Effect.withSpan("getTelemetryIdentity"),
);
```

A named program made by joining other programs. There is no function that *is* `getTelemetryIdentity`: `hashTelemetryId` is handed
over, and the one arrow is an error handler. In Python terms: `get_identity = compose(upsert, hash_id)`. It is a name worth a node in
a tree, and it is not a function. No rule about functions will ever name it; [05](05-the-options.md) §1.6 comes back to it.

### D. The service and its layer

```ts
export class Analytics extends Context.Service<Analytics, { record: …; flush: … }>()("id") {}   // 1. the interface
export const make = Effect.gen(function* () { … return Analytics.of({ record, flush }); });      // 2. an implementation
export const layer = Layer.effect(Analytics, make);                                               // 3. the wiring
const analytics = yield* Analytics;  yield* analytics.record("x");                                // 4. a user
```

This is dependency injection. The user (4) only knows the interface (1). Which implementation runs is decided by which layer the
program was started with (3), far away. In Python terms: a function takes a `Protocol`, and a container decides at start-up which
class it gets.

The type checker resolves `analytics.record` to the **interface's property**, which has no body. So step 4 never reaches step 2.

### E. The builder chain

```ts
const useStore = create<State>()(devtools(immer((set) => ({ … }))));     // zustand: the function is three calls deep
const cmd      = Command.make("serve", { … }).pipe(Command.withHandler((args) => …));
const Page     = lazy(() => import("./Page"));
```

The function is not what the name stands for. `useStore` is a hook; the arrow only builds the first state. `Page` is a component; the
arrow only loads it. These look exactly like pattern A to a parser.

### F. The plain callback

```ts
const active = runs.filter((run) => run.active);
const tasks  = useProjectStore((s) => s.tasks);
const timer  = setTimeout(() => flush(), 1000);
const rows   = yield* Effect.forEach(items, (item) => load(item));
```

The name holds data. The arrow is a helper. This is the largest group everywhere, and it must stay unnamed.

| Counted (a function that is an argument, its call held by a `const` or a property) | T3 server | T3 web | V-NOC | vscode |
|---|---|---|---|---|
| all of them | 5,846 | 2,797 | 515 | 10,050 |
| a method called on a value: `.map`, `.filter`, `.find`, `.some`, `.reduce`, … | about 1,400 | about 1,500 | about 65 | about 7,000 |
| a store selector with no call inside: `useStore((s) => s.x)` | — | about 200 | about 245 | — |

## 4. How one piece of Effect code reaches another

Counted on T3's server, roughly (names matched inside one file, with no scopes, so read them as sizes):

| The way | Example | Count | Today |
|---|---|---|---|
| a call of a plain def of the same file | `hash(raw)` | 13,750 | resolved |
| a call of an `Effect.fn` name of the same file | `send(event)` | 3,788 | a library leaf, `Effect.fn()()` |
| a member call on a variable that came from `yield*` of a tag | `analytics.record("x")` | about 6,400, library services included | `Unresolved(function_typed_value)` |
| `yield*` of an `Effect.gen` name of the same file | `yield* loadId` | 186 | no edge |
| a program handed to a library function | `Layer.effect(Analytics, make)` · `Effect.runPromise(program)` | not counted | a library call; `make` is not a def, so nothing is handed over |

All calls in the server: 101,802.

## 5. What is coming

The same three ideas are in most of the newer TypeScript libraries, so the next films (a Vercel app, a Cloudflare worker, opencode) are
likely to show them. I have **not** opened those codebases; this list is from knowing the libraries, so treat it as what to measure.

| Idea | Where |
|---|---|
| A: a function wrapped at its definition | Effect; tRPC and oRPC procedures (`publicProcedure.query(async () => …)`); TanStack Start (`createServerFn().handler(…)`); Next.js route handlers wrapped for auth; Hono and Cloudflare handlers (`app.get("/", (c) => …)`, which is a statement, not a `const`) |
| B: a named computation | signals (`computed(() => …)`), Jotai and Effect atoms, vscode's `derived`, React Query's `queryOptions({ queryFn: () => … })` |
| D: an interface resolved by wiring | Effect services, NestJS and Angular injection, any `Context` + `Provider` |

Next: [04 what is affected](04-what-is-affected.md)
