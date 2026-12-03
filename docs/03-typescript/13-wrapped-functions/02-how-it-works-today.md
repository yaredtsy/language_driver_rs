# 03.13.2 How it works today

```
from a file to a tree
├── stage 1  the outline ──────── which functions get a name ─────────────── typescript-syntax, text only
├── stage 2  ownership ────────── which def a call site belongs to ───────── typescript-analysis, the walk
├── stage 3  the callee ───────── what a call site reaches ───────────────── the engine first, then the context layer
└── stage 4  the tree ─────────── what is drawn ──────────────────────────── core: graph → render → wire
```

A wrapped function falls out at stage 1, and every later stage inherits that. This file walks the four stages with one line of code:

```ts
const record = Effect.fn("Analytics.record")(function* (event: string) { return yield* send(event); });
```

## Stage 1: the outline (which functions get a name)

**What it is.** `typescript_syntax::outline(text)` reads one file's text and lists its defs. It uses the parser only, never the type
checker. That is on purpose: V-NOC builds its tree from it for every file, so it must be fast, and it must give the same answer whether
or not the project's dependencies are installed.

**The rule** (`languages/typescript/docs/qualnames.md`, frozen since `typescript-v0.1.0`):

```
a function is a def when it has a name
├── it is declared with one ───────── function f() {}   ·   a method   ·   class C {}
├── it is an expression with one ──── run(function step() {})                         named `step`
└── a `const` holds it directly ───── const f = () => {}   ·   handle = () => {} in a class
                                      (and a property of a const's object literal, D21)
```

`record`'s function is none of these. It is an argument of a call, and it has no name of its own. The rule says so in words: "an
anonymous function passed as an argument: no name. Its calls belong to the enclosing def."

**Why this rule.** The plan's first rule for TypeScript is "follow the engine". For "what is a def" we copied the engine's **call
hierarchy** (the editor feature "show callers"), which names exactly the list above
([`../09-module-def.md`](../09-module-def.md) §2). It was the safe choice: a name the engine also uses.

> **One thing the choice hid.** The engine has a second feature that names things, the **document outline** (the list of symbols an
> editor shows for a file). It does name a callback: `Effect.fn("Analytics.record") callback` (`tsrs_ls/src/symbols.rs:676–681`, read,
> not run). So "follow the engine" has two answers here, and we took the stricter one.

**The second half of the rule: names inside.** "An anonymous function adds nothing: what is inside is named from what is around it."
So a def written inside `record`'s function is named as if that function were not there. On T3 Code's server, 1,621 of today's 6,210
function defs are in that position.

## Stage 2: ownership (which def a call belongs to)

Every call site must belong to one def, or it is in no tree. The rule (CLAUDE.md, "decisions already made"): **calls inside an
anonymous function belong to the enclosing def.** In Python terms: the calls in a `lambda` are drawn under the function that wrote
the `lambda`.

For `send(event)` inside `record`'s function: the enclosing def is searched going outward. `record`'s function is not a def. `make`'s
function (`Effect.gen(function* () {…})`) is not a def. So the owner is **the file itself**, the module def (D32).

```
who owns `send(event)`
record's function ── not a def ──▶ make's function ── not a def ──▶ the file  ✔
```

That is why the tree of `store.ts` in [01](01-the-problem.md) §3 is one flat list. On V-NOC this was the right repair: a few
components per file. In a T3 Code service file it means hundreds of calls from dozens of functions under one node.

## Stage 3: the callee (what a call reaches)

For a call site, the analyzer asks the engine "which declaration does this call resolve to?" and then, if the engine cannot say, asks
the context layer (TC1–TC5) what values the callee can hold.

| The call | The engine says | What we draw | Why |
|---|---|---|---|
| `hash(raw)` | the function declaration `hash` | `hash` | a def |
| `readFile("/state/id")` | the arrow held by `const readFile` | `readFile` | a def |
| `send(event)` | the call's signature comes from Effect's types: `Effect.fn` returns a function type written in the library | a library leaf, `Effect.fn()()` | D56: a function a library made is drawn as external, named after the call that made it |
| `analytics.record(…)` | a property `record` of the service's interface, typed as a function. No body | `Unresolved(function_typed_value)` | D16 |
| `yield* identity` | — | nothing | it is not a call, so it is not a site |

The context layer could know that `send` holds "the result of calling `Effect.fn(…)(f)`". But it does not follow what a call
**returns** until TC6, and for a library function it never will: TC6 reads the bodies of project functions, and `Effect.fn`'s body is
in `node_modules` (D65 says no hand-written table of what library functions return, for now).

So at stage 3 a wrapped function is unreachable twice: it is not a def (stage 1), and even if it were, the call of its name resolves
to the library.

## Stage 4: the tree (what is drawn)

Nothing special happens here. The graph is drawn as it is: under `start`, four library leaves; under the file, a flat list.

One mechanism of stage 4 matters for the fix, because it already exists and already does the right thing. A def that is **handed
over** instead of called gets an edge marked `[Passed]`, and the solver walks into it (D22,
[`../../02-tree-rules/06-passed-edges.md`](../../02-tree-rules/06-passed-edges.md)). Today, for the one wrapped shape that *is* a def:

```ts
const Memo = memo(function Memo() { work(); });
```

```
src/a.ts
├── memo
└── Memo [Passed]
    └── work
```

So the tree already knows how to say "this function was written here and given to `memo`". The wrapped functions only lack a name.

## The decisions that made today's shape

None of them is wrong. Together they leave this gap.

| Decision | What it says | What it does here |
|---|---|---|
| "follow the engine" | take the engine's answer; write no resolver of our own | the def rule is the call hierarchy's, which has no wrapped functions |
| rule 10 | a qualname never changes after the first tag | the names of defs inside a wrapped function are frozen as top-level names |
| phase-1 rule | an anonymous function's calls belong to the enclosing def | a wrapped function's calls go to the file |
| D32, the module def | a file's own code is an entry | nothing is lost, everything is flat |
| D56 | a function a library made is drawn as a library leaf | a call of a wrapped name stops |
| D16 | a call through a function-typed value is `Unresolved` | a service call stops |
| D65 | no table of what library functions return | `Effect.fn(f)` is never read as `f` |
| D58 | an arrow's calls stay with the def that writes it; TC7 not scheduled | no plan yet names or moves arrows |

Next: [03 the patterns](03-the-patterns.md)
