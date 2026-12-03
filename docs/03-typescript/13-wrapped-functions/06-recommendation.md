# 03.13.6 What I recommend

```
the recommendation
├── 1. the idea in one sentence
├── 2. the design, layer by layer
├── 3. the steps (W0 … W4), each with its proof
├── 4. the decisions that are yours
├── 5. what I did not check
└── 6. how the numbers were made
```

## 1. The idea in one sentence

**A def is a function its author gave a name**, and in TypeScript there are three ways to give one: declare it (`function f`), hold it
(`const f = () => …`), or **hold the call that wraps it** (`const f = wrap(() => …)`). Today we know the first two. The third is
TypeScript's decorator, and Python's analyzer already treats a decorated function as the function.

This replaces "a def is what the engine's call hierarchy names" as the rule for *what is a def*. "Follow the engine" stays the rule
for *what a call reaches*.

## 2. The design, layer by layer

| Layer | I recommend | Why this one | The option I would not take, and why |
|---|---|---|---|
| 1. naming | **N2**: the binding names it, anywhere a held arrow is a def today, with the three text filters | the only option that finds `record` inside `make` (3 of 4 on T3's server are not at the top) and still drops `.map`; needs no checker and no list | N1 misses most of Effect. N3 makes stored names depend on a setting. N5 is 27,000 defs |
| 1. the fact | **`wrapped_by` on the def** | the question "which wrappers matter" moves out of the analyzer, to where it can change without renaming | compiling a list of libraries into the outline |
| 2. names inside | **S1**: names stay; the tree's `parent` is right | rule 10 holds as written, and nothing stored moves on any project | S2 is the cleaner naming, but it renames a quarter of the defs of an Effect codebase and needs rule 10 amended. Worth it only if you want unique names per service |
| 1. ownership | the new def owns its calls, and **the def it is written in hands it over** (`[Passed]`, D22) | no call leaves the tree; the kind of edge exists | — |
| 3. links by name | **L3**: Python's rule, when the checker shows the signature was kept | Python is the reference, and the evidence replaces Python's hand-written list, as D65 asked | L2 draws `Page()` into a loader |
| 4. running a value | **R1 now, R2 later** | R1 costs nothing; R2 is a new kind of site and only 186 sites on T3's server | — |
| 5. services | **V2**, after a spike | it is the plan's own "show implementations", it names no library, and it is the largest group (about 6,400 sites) | V3 teaches the analyzer one library |

What this is **not**: a list of Effect functions, a special case for `forwardRef`, or a change to one release. It is one new way for a
function to have a name, one new fact on a def, and two uses of mechanisms that exist (the hand-over edge, the checker's signature).

## 3. The steps

Each step ends with a proof, and a tag is possible after W1.

| Step | Do | Proof | Who |
|---|---|---|---|
| **W0** measure and spike | (1) a counter in the real outline: the candidates of N2, by callee, by level, with each filter's drop, on T3 Code, V-NOC, vscode, hono and the next film repositories. (2) a spike: for `const x = wrap(f)`, can the checker give the parameters of `x` and of `f` to compare (L3)? (3) a spike: does "go to implementations" list a property of an object literal (V2)? Spike code in `languages/typescript/spikes/`, deleted when answered | three answers in `languages/typescript/engine/`; the junk list read by you | coder, then you |
| | **your decisions** (§4) | | you |
| **W1** the outline | N2 + S1 + `wrapped_by` in `typescript-syntax`; `qualnames.md` gains its rows first; one fixture per row of the table in [01](01-the-problem.md) §1 plus: inside a wrapped function, curried, `.pipe` after, two functions (not named), `await` (not named), `.map` (not named), a selector (not named), `lazy`, a class property | on the whole corpus, every def of the old outline is in the new one with the same qualname, occurrence and range | coder |
| **W1b** ownership | `typescript-analysis`: the new def is a body; its calls leave the file; the def it is written in hands it over; D22 by name reaches a wrapped def (`Layer.effect(Analytics, make)`, `{ record }`) | the coverage scan reads "missed 0"; the number of call edges is unchanged on every fixture and on the four sample projects, only their owner moves; `policy.md` rows | coder |
| | **tag** (outline and ownership together, never one without the other) | the driver is re-pinned; the film resumes | you |
| **W2** links by name | L3, if the spike said yes | the tree of `start` reaches `onTurn`; `lazy` and `create` fixtures stay leaves; the "library-made functions" counter falls and nothing else moves | coder |
| **W3** services | V2, if the spike said yes | `analytics.record` reaches `record`, marked as possible; an interface with two implementations draws both | coder |
| **W4** running a value | R2 | `yield* loadId` reaches `loadId` | coder |
| later | compositions as a def kind ([05](05-the-options.md) §1.6); TC6 for a project's own wrappers | | |

W1 and W1b ship in one tag: an outline that names `record` while its calls are still under the file would draw them twice or lose them.

**Where it sits among the work in flight.** The cost steps (C1–C5, branch `ts-cost`) measure tables per request, and W1b adds defs, so
W1b should start from a point where a cost step is closed, on a branch of its own. W0 touches nothing and can start now.

## 4. The decisions that are yours

| | Question | My answer | What it blocks |
|---|---|---|---|
| **Q-WF1** | Is "a function held through a wrapping call is a def, named by its holder" the rule? It changes what `qualnames.md` lists under "not a def" | yes | everything |
| **Q-WF2** | Which filter: N1 (top of file), N2 (three filters, anywhere), or another, after W0's list? | N2, confirmed by reading the list W0 prints | W1 |
| **Q-WF3** | May `Def` in `core/` get the optional field `wrapped_by`, with Python filling it from decorators so that two languages use it (rule 5)? | yes | W1 |
| **Q-WF4** | Names inside: S1 (nothing stored changes) or S2 (a scope opens; rule 10 amended, with a `former_qualname` to migrate)? | S1 | W1. It is the one answer that cannot be changed after the tag |
| **Q-WF5** | May a call of a wrapped name reach the wrapped def when the checker shows the signature was kept (L3)? It is Python's decorator rule, and the "later way with no table" of D65. With which basis on the edge: `Name`, or a mark of its own? | yes; `Name`, as Python's, unless the spike shows cases that need a weaker word | W2 |
| **Q-WF6** | May a member call through a project interface draw its implementations as *possible* (V2)? It is the "show implementations" step of the seam note | yes, after the spike | W3 |

And one for the film, not for the analyzer: until W1 is tagged, either film a codebase that is not in this style, or say in one line
that Effect-style code is coming. I would not rush W1: its names are stored for good, and W0 is a small step that touches no shipped code.

## 5. What I did not check

- **T3 Code with its dependencies installed.** Every count on T3 Code is syntax. What our call graph resolves there, and what the
  context layer costs there, is not measured (the install needs disk this machine does not have free).
- **The engine's two features** (`symbols.rs` naming callbacks, `provide_implementations`) are read, not run.
- **L3's evidence.** That `Effect.fn(…)(f)` and `f` have the same parameters in the checker's eyes is my reading of Effect's types, not
  a test. W0 (2) is that test.
- **How V-NOC keys a stored doc** (marker or qualname), and whether its driver needs a change for a def with `wrapped_by`. In the
  `vnoc` repo.
- **The next film repositories.** [03](03-the-patterns.md) §5 is from knowing the libraries.
- **JavaScript files** (`.js`, `.jsx`, `.mjs`). The rule is the same text rule; (b) reads `import` lines, and a CommonJS file has
  `require` instead. W0 should count it.
- **`hono`** was not measured (it is not in the corpus folder on this machine).

## 6. How the numbers were made

Throwaway scripts, not in git, run on 2026-12-03. Each parses every `.ts` / `.tsx` file that is not a `.d.ts`, a test file
(`.test.` / `.spec.` / `.bench.`) or under a test folder, with the TypeScript 5.8 parser. No types.

| Script | What it does | Used in |
|---|---|---|
| `shapes` | for every function with a body: is it declared, held directly, or an argument; and going up from its call, what holds the result (a `const`, a property, a `return`, a statement) and whether another call or a chain is in between | [03](03-the-patterns.md) §2, §3 |
| `rule` | applies the shared shape of [05](05-the-options.md) §1.1 and the filters (a), (b), (c) one after another, and lists the callees kept and dropped | [05](05-the-options.md) §1.3 |
| `renames` | of today's function defs, how many have, as their nearest enclosing function, an anonymous one that the rule would name | [04](04-what-is-affected.md) §1.1 |
| `links` | per file, with names matched and no scopes: calls of an `Effect.fn` name, `yield*` of an `Effect.gen` name, member calls on a variable bound by `yield*` of something that is not a call | [03](03-the-patterns.md) §4 |

The analyzer runs of [01](01-the-problem.md) used `typescript-cli` built from branch `ts-cost` (`outline` and `calls`), on T3 Code at
`450925de` and on a 60-line program with `effect` 4.2.0 installed.

They imitate our rules; they are not our outline. W0 replaces them with a counter in the real one.
