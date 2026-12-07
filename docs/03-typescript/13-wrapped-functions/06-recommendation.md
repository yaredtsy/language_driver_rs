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
| 2. names inside | **S1**: names stay, and `parent` stays, as D21's arrows do today ([08](08-w1-the-outline.md) §2) | rule 10 holds as written, and nothing stored moves on any project | S2 is the cleaner naming, but it renames a quarter of the defs of an Effect codebase and needs rule 10 amended. Worth it only if you want unique names per service |
| 1. ownership | the new def owns its calls, and **the def it is written in hands it over** (`[Passed]`, D22) | no call leaves the tree; the kind of edge exists | — |
| 3. links by name | **L3**: Python's rule, when the checker shows the signature was kept | Python is the reference, and the evidence replaces Python's hand-written list, as D65 asked | L2 draws `Page()` into a loader |
| 4. running a value | **R1 now, R2 later** | R1 costs nothing; R2 is a new kind of site and only 186 sites on T3's server | — |
| 5. services | **V2**, after a spike | it is the plan's own "show implementations", it names no library, and it is the largest group (about 6,400 sites) | V3 teaches the analyzer one library |

**Changed on 2026-12-04, after a review of this folder** (the numbers are in [05](05-the-options.md) §1.3, §3, §5):

| Layer | Now | Why |
|---|---|---|
| 1. naming | N2 **plus (d)**: the function is the first argument of its call | start narrow, because a def can be added later and cannot be taken away. (d) drops the data-first calls and keeps every `Effect.fn` and `useCallback`; "the only argument" would lose 219 `Effect.fn` functions and all `useCallback` |
| 3. links by name | L3, with the evidence read on the **wrapper's declaration**, in three classes | the class decides the edge: a normal edge, an edge with the basis `Type`, or no edge. No new basis in `core/` |
| 5. services | V2 unchanged, **named as an exception** to "never guess" in its decision row | every implementation is drawn with the same mark. A rule on "exactly one" would depend on test files: 188 of 239 services on T3's server have a test double |

**Changed on 2026-12-05 (D82): layer 5 is not V2.** Q-WF6 was answered with its option 4. The search for implementations lists what callers
pass (D60) and lists implementers (Q-TC5, D36); I had missed both when I recommended it. Services are step S4 of
[`14-stubs/`](../14-stubs/README.md): the library's behaviour is said by a stub row, and the value is followed. W2 is written out there too
([`14-stubs/07`](../14-stubs/07-w2-links-by-name.md)), because its evidence is a row. The rows "5. services" above, "W3" in §3 and "Q-WF6" in §4
are kept as they were written, for the record.

What this is **not**: a list of Effect functions, a special case for `forwardRef`, or a change to one release. It is one new way for a
function to have a name, one new fact on a def, and two uses of mechanisms that exist (the hand-over edge, the checker's signature).

## 3. The steps

Each step ends with a proof, and a tag is possible after W1. **W0, W1 and W1b are written out to be built** in
[07](07-w0-measure-and-spikes.md), [08](08-w1-the-outline.md) and [09](09-w1b-ownership.md); where a row below and those files differ,
the files are right.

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

**Answered 2026-12-04** (D76–D79 in [`docs/07`](../../07-decisions-and-questions.md)): Q-WF1, Q-WF2, Q-WF3 as recommended; Q-WF4 **S2**, not S1;
Q-WF7 keep (c), with a marked holder a def without it; `useMemo` a def. Q-WF5 and Q-WF6 wait for the spikes.

| | Question | My answer | What it blocks |
|---|---|---|---|
| **Q-WF1** | Is "a function held through a wrapping call is a def, named by its holder" the rule? It changes what `qualnames.md` lists under "not a def" | yes | everything |
| **Q-WF2** | Which filter: N1 (top of file), N2 (three filters, anywhere), or another, after W0's list? | N2 plus (d), the function is the first argument; widened later only from what W0's list shows | W1 |
| **Q-WF3** | May `Def` in `core/` get the field `wrappers` (a list of callee texts, empty for a plain def; [08](08-w1-the-outline.md) §4), with Python filling it from decorators so that two languages use it (rule 5)? | yes | W1 |
| **Q-WF4** | Names inside: S1 (nothing stored changes) or S2 (a scope opens; rule 10 amended, with a `former_qualname` to migrate)? | S1 | W1. It is the one answer that cannot be changed after the tag |
| **Q-WF5** (answered 2026-12-07: **D84**, by the wrapper's row, not by the class of evidence) | May a call of a wrapped name reach the wrapped def when the checker shows the signature was kept (L3)? It is Python's decorator rule, and the "later way with no table" of D65. With which basis on the edge: `Name`, or a mark of its own? | yes, by the class of evidence ([05](05-the-options.md) §3): the function's type comes back = a normal edge; its parameter list comes back = the basis `Type`; the lists only happen to agree = no edge. The spike counts each class first | W2 |
| **Q-WF6** | May a member call through a project interface draw its implementations as *possible* (V2)? It is the "show implementations" step of the seam note | yes, after the spike, as a stated exception to "never guess" with its own decision row; the same mark for one implementation or five, and the site stays counted. Which mark (`Likely` is D28's) is part of the question | W3 |
| **Q-WF7** | Filter (c) makes "is a def" depend on the function's body: `useCallback(() => item, [item])` is not a def, and becomes one when a call is added inside ([07](07-w0-measure-and-spikes.md) §2.2). Keep (c)? | yes: without it every store selector is a def (about 245 on V-NOC), and a function worth a marker nearly always calls something | W1 |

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
| `rule`, two more columns (2026-12-04) | of what N2 names: the function is the only argument of its call; the function is the first argument | [05](05-the-options.md) §1.3 |
| `svc` (2026-12-04) | text only: for each `class X extends Context.Service`, the places that give `X` an object, in test files and outside them | [05](05-the-options.md) §5 |
| `links` | per file, with names matched and no scopes: calls of an `Effect.fn` name, `yield*` of an `Effect.gen` name, member calls on a variable bound by `yield*` of something that is not a call | [03](03-the-patterns.md) §4 |

The analyzer runs of [01](01-the-problem.md) used `typescript-cli` built from branch `ts-cost` (`outline` and `calls`), on T3 Code at
`450925de` and on a 60-line program with `effect` 4.2.0 installed.

They imitate our rules; they are not our outline. W0 replaces them with a counter in the real one.
