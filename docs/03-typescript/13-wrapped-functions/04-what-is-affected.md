# 03.13.4 What is affected

```
a fix touches
├── 1. inside the analyzer
│     ├── the outline and its frozen names ──── rule 10
│     ├── who owns a call ───────────────────── every file's tree changes shape
│     ├── the counters and the snapshots
│     └── the context layer and its cost
├── 2. outside the analyzer
│     ├── V-NOC's tree, markers, stored data
│     ├── tours and entries
│     └── what the release says
├── 3. the other languages
└── 4. what is NOT affected
```

"Most people might be using it like this" is the right worry, so this file lists everything, the small things too.

## 1. Inside the analyzer

### 1.1 The outline and its frozen names

**Adding a def is allowed.** Rule 10: "adding a kind of def is fine; changing how an existing def is named is not."

**Naming it is where rule 10 bites.** A function opens a scope for the names inside it (`outer.<locals>.inner`). An anonymous function
opens none. If a wrapped function becomes a def and behaves like every other function, the defs inside it get a longer name:

```ts
export const make = Effect.gen(function* () {
  const enqueueBufferedEvent = (event) => { … };
});
```

```
today                              if `make` opens a scope
enqueueBufferedEvent               make.<locals>.enqueueBufferedEvent      ← a stored name changes
```

How many defs are in that position (counted: today's function defs whose nearest enclosing function is anonymous and would get a name):

| Codebase | Function defs today | Inside a wrapped function |
|---|---|---|
| T3 server | 6,210 | **1,621** (26%) |
| T3 `packages/` | 6,701 | 860 (13%) |
| T3 web | 10,506 | 24 |
| V-NOC | 937 | 16 |
| vscode | 22,338 | 25 |

So the price of "names inside change" is almost nothing on ordinary code and a quarter of the defs on Effect code. It is one of the
decisions of [05](05-the-options.md) §2, and there is a way to pay nothing.

**Two defs with one qualname become more common.** `record` in one service and `record` in another, in the same file, both named
`record`. That is already allowed ("a qualname is not unique in a file": the n-th one is its `occurrence`, and the marker tells them
apart for good). It only gets more frequent.

**The marker.** A marker lives in the JSDoc block above the def. For `const record = Effect.fn(…)(function* …)` that is the block
above the `const`, exactly where it is for `const f = () => {}` today. No new placement.

### 1.2 Who owns a call

Today the calls inside a wrapped function belong to the file. When it becomes a def, they belong to it. Rule 8 ("never fewer calls in
the tree") then needs an edge from the file to the new def, or its calls would be in no tree at all. That edge exists as a kind
already: the hand-over (`[Passed]`, D22), drawn where the function is written.

```
today                            after (same calls, grouped)
src/store.ts                     src/store.ts
├── Effect.gen                   ├── Effect.gen
├── readFile                     ├── loadId [Passed]
├── hash                         │   ├── readFile
├── Effect.fn                    │   └── hash
├── hash                         ├── make [Passed]
├── Effect.fn                    │   ├── send [Passed]
└── …                            │   │   └── hash
                                 │   └── record [Passed] …
```

Every file that has a wrapped function gets a tree of a different **shape**. No call disappears and none is added; they move one or
two levels down. Every stored golden tree of such a file changes.

### 1.3 The counters and the snapshots

| What | How it moves |
|---|---|
| the outline snapshots of `typescript-syntax` | new rows only. A proof step: on the whole corpus the old outline is a subset of the new one, name for name |
| `Stats`: contexts, edges | more contexts (one per new def), the same call edges, more passed edges |
| "library-made functions" (D56) | falls, if a call of a wrapped name is linked (layer 2) |
| `function_typed_value` | falls, if services are linked (layer 4) |
| the coverage scan (`sem/coverage.rs`) | must still read "missed 0": it is the test that a moved call is not a lost call |
| the five golden entries on V-NOC and postcss | `TaskDetailPanel` reads three stores through selectors (D21); whether its tree changes depends on the rule chosen. Read by hand before blessing |
| `policy.md` | new rows; it is a test, so the rows come before the code |

### 1.4 The context layer and its cost

A def is a body the layer builds a table for. On T3's server the fix adds about 3,800 defs to about 7,000. The cost work in flight
(steps C1–C5 on branch `ts-cost`) measures tables per request, so its numbers move, and a new def kind should not land in the middle of
a cost step. Not measured: how much. Nobody has run the analyzer on T3 Code with its dependencies installed (about 3 GB of disk is
free on this machine).

Two decisions of the layer meet this one:

- **D58** says an arrow's calls stay with the def that writes it, and the phase that would move them (TC7) is not scheduled. Naming a
  wrapped function is a small, exact piece of what TC7 was about: it moves the calls of the arrows that have a name, and no others.
- **TC6** (return values) would follow a *project* wrapper such as `withAuth` by reading its body. It does not help with a library
  wrapper, whose body we never read.

## 2. Outside the analyzer

| What | Effect |
|---|---|
| **V-NOC's tree** | new nodes appear in files that have wrapped functions. A file whose functions are all wrapped goes from "almost empty" to full |
| **stored docs keyed by a qualname** | untouched if no existing name changes; orphaned for the defs of §1.1 if names inside change. Whether V-NOC keys a doc by the marker or by the qualname decides how much that matters: **not checked**, it is in the `vnoc` repo |
| **stored call trees** | recomputed; any saved selection inside a file's own tree moves |
| **tours** | a stop can be a function instead of `file:line`. This is the film's need, and layer 1 alone gives it |
| **entries** | `calls --entry record` works. With two `record`s in a file the driver must ask which (it already must, for getters and setters) |
| **the driver** | re-pinned to a new tag; no code change expected, since a def is a def. **Not checked** |
| **the release text** | 0.5.0 says "TypeScript supported". It is true for the styles the corpus had. Effect-style code is worth one honest line until the fix ships |

## 3. The other languages

| Language | The same pattern | State |
|---|---|---|
| Python | a decorator on a `def` | solved, and it is the model for layers 1 and 2 ([01](01-the-problem.md) §4) |
| Python | `handler = wrap(lambda req: …)` | not a def (a `lambda` never is). Rare, because decorators exist |
| Rust | `static X: LazyLock<T> = LazyLock::new(\|\| …)` · `let f = wrap(\|x\| …)` · a closure handed to a builder | a closure is not a def in Rust's layer 1 either. It is Rust's Q-RC1, answered by D54 and not built. Whatever TypeScript decides is the precedent |
| Bend | a lambda passed to a project function | moved under the function that calls it (D54), built |

Rule 5 (the rule of two) applies to anything this adds to `core/`: the only candidate is one optional field on `Def`
([05](05-the-options.md) §1.5).

## 4. What is not affected

- A function declared with `function`, a method, a class, `const f = () => {}`: named as today, in every option of this folder.
- A callback that is not held by a name (`xs.map(x => …)` as a statement or an argument): stays anonymous, its calls stay with the
  enclosing def.
- The wire format, the graph types, the renderer: no new kind of node or edge is needed for layers 1 and 2. Layer 4 may need one mark.
- Python and Rust code and tests.

Next: [05 the options](05-the-options.md)
