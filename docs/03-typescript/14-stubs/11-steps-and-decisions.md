# 03.14.11 The steps on one page, the decisions that are yours, what I did not check

```
├── 1. the steps, in order
├── 2. what the film's path gets, and when
├── 3. the decisions that are yours
├── 4. what I did not check
├── 5. sources
└── 6. how the numbers were made
```

## 1. The steps, in order

| Step | Builds | Needs | Changes a graph | Proof | File |
|---|---|---|---|---|---|
| **S0** | five spikes: the census, row → declaration, the words on real rows, keys, the ground | nothing; runs beside W1's tag | no | `engine/15-stubs.md` written; [02](02-the-conditions.md) §9 filled | [04](04-s0-measure-and-spikes.md) |
| | **your decisions**: Q-ST2 (the format), Q-WF5 | S0 | | | §3 |
| **S1** (**done** 2026-12-08, 658 / 0 / 13) | the format, the parser, the shipped files, `--stubs` | Q-ST2 | no | every refusal reported with its line; the suite unchanged | [05](05-s1-the-format-and-the-parser.md) |
| **S2** (**done** 2026-12-10, 705 / 0 / 13) | a row finds its function; the derived classes; `stubs check`, `stubs missing` | S1, spike 2 | no | spike 2's table as tests; four import spellings, one row | [06](06-s2-finding-the-function.md) |
| **W2** (**done** 2026-12-10, `8a10c1c`..`694bc01`) | a call of a wrapped name reaches its def | S2, W1's tag, Q-WF5 | **yes**, at every precision | the edge dump: only library leaves and holder calls change (V-NOC 47 sites, T3 4,151; cost flat) | [07](07-w2-links-by-name.md) |
| | **tag**, yours | | | | |
| TC6 | return values (its own plan) | | yes | [`12-context-layer/10`](../12-context-layer/10-tc6-return-values.md) | |
| **S3** | the value of a library call; `yield*`; `keeps`; `bind` as a row | S2, TC6 steps 1–6, a design round | yes, layer on | the bound-function fixtures unchanged; the per-site measure | [08](08-s3-values-through-a-library.md) |
| **S4** | keys: services, context (the old W3) | S3, W2, Q-ST1, spike 4 | yes, layer on | `onTurn → record` on the Effect probe | [09](09-s4-keys-and-services.md) |
| | **tag**, yours | | | | |
| **S5** | the user's guide; Python's six rows; the move to `core/` | S2 for the guide; a Python build for the rest | no | Python's suite unchanged | [10](10-s5-users-python-core.md) |

**Decided on 2026-12-07 (D86):** one step before W1's tag, **W1c** of the wrapped-functions plan
([`13-wrapped-functions/10`](../13-wrapped-functions/10-w1c-members-written-in-place.md)): it names the members S4 ends at, and it
renames, so it belongs in the release that already does. The order is the owner's (Q-WF10).

S1 and S2 change nothing a user sees, so they can be built while W1's tag and TC6 are in work, on a branch of their own. S3 and S4
are designed in outline only: each has a "designed first" row, and the parts marked `[design]` come back to this session.

**Every step keeps the rule for every phase** of [`../README.md`](../README.md), and the standing proofs of the context layer: every
existing snapshot unchanged where the step says "no"; the sweep's "sites drawn at `Default` and missing at `Precise`" at 0.

## 2. What the film's path gets, and when

`start → onTurn → record → send → hash` on T3 Code's shape of code (the Effect probe):

| After | The tree of `start` shows |
|---|---|
| W1 (built) | `start`, and `onTurn` as a library leaf; `make → record → send → hash` through hand-overs |
| W2 | `start → onTurn`; `record → send → hash`. The step `onTurn → record` is still unresolved |
| S4 | the whole path, with `analytics.record` marked open |

## 3. The decisions that are yours

**Decided on 2026-12-05 (D82):** no search for implementations (Q-WF6: option 4); library behaviour is described by rows, shipped and
user-written; data in TOML; a bad row is skipped and reported; the format is fixed only after S0.

**Answered on 2026-12-07** (rows kept below with the answer in front): Q-WF5 = D84, Q-ST1 = D85, Q-ST2 = D83, Q-ST3 = D86, Q-ST5 (Q-WF8) = D87. The order of §1 is D86's: W1c, W1 commit 5, tag `typescript-v0.5.0`; S1 on its own branch `ts-stubs-s1`, merged after that tag.

**Open:** Q-ST4.

| | Question | My answer | Blocks |
|---|---|---|---|
| **Q-WF5** (answered: **D84**, yes) | May a call of a wrapped name reach the wrapped def, when the wrapper's row says the name is the function (class 1, class 2, or a written row)? It applies at every precision, so the default trees change | yes. It is Python's rule for a decorator that keeps the signature | W2 |
| **Q-ST1** (answered: **D85**, (a)) | With no provider in the request, what does a read of a key give: (a) what the key's own file binds, (b) every bind in the program, (c) nothing? | (a), and the site stays open ([09](09-s4-keys-and-services.md) §3) | S4 |
| **Q-ST2** (answered: **D83**, two parts) | Is the format of [03](03-the-design.md) §1–§2 the one to fix, with the words S0's spike 3 adds or drops? | **fix it in two parts** ([03](03-the-design.md) §2.6, 2026-12-06). Fixed now: the file, how a row finds its function, which row wins, and the two sentences a row drew an edge with in spike 3. Every other word is read by the parser and fixed at the tag of the step that uses it (S3, S4). None of spike 3's three missing words is added now | S1 |
| **Q-ST3** (answered: **D86**, yes, after W1c and the tag) | The order: S1, S2 and W2 **before** TC6 (your order of 2026-12-04 was W1's tag, then TC6)? | yes for S0 now and W2 before TC6: W2 needs no TC6 and gives the film two of its three missing steps. S1 and S2 are small | the order only |
| **Q-ST4** | May `core/` depend on the `toml` crate at S5, or does the parser stay a small crate beside it? | `core/`; it is one well-known crate, already in two lockfiles | S5 step 3 |
| **Q-ST5** (2026-12-06; **now Q-WF8**, answered: **D87**, C) | A function held by a property of an object literal that **no `const` holds** is not a def today (D21 (2)): `return Svc.of({ run: Effect.fn("x")(function* () {…}) })`, `create()((set) => ({ load: () => … }))`. May it become one? | designed and counted in the wrapped-functions plan: [`13-wrapped-functions/10`](../13-wrapped-functions/10-w1c-members-written-in-place.md), step **W1c**. My answer there: wrapped members in any literal, and arrows of a literal a function gives back; not the callbacks of an argument literal. It covers 804 to 871 of the 989 calls of [09](09-s4-keys-and-services.md) §2a. It asks that `typescript-v0.5.0` wait for it, since it renames | C15's targets; 27% of S4 on T3 |

Not asked here, and still open in its own plan: W4 (an edge for `yield* program`).

## 4. What I did not check

- **Every row in this folder is a sketch.** None has been matched against its library or run. Spike 3 writes the real ones.
- **The call side of matching.** A row → its declarations ran in spike 2 (sitting 1: eleven cases, public items only). That a call is
  matched by the name it calls ([03](03-the-design.md) §3.2, rewritten 2026-12-05) is **not run**: S0 sitting 1c
  ([04](04-s0-measure-and-spikes.md) §4.1). The same engine calls are used by the resolver today, on other inputs.
- **How many names have two forms that need different sentences** (no word picks an overload in format v0), and how many calls
  reach a library function through a value. Sitting 1c counts both.
- **How `stubs missing` spells the declaring module** when the project never imported it by name ([03](03-the-design.md) §3.3a).
- **Class R** (returns what its argument returns, by type) is new and not counted.
- **What `yield* Key` is to the checker**, and whether a `[[type]]` row can be matched. Spike 4 B.
- **How many reads of a key end at a def once TC6 and S3 follow a bind's value**: 894 of T3's 3,707 calls pass through a value
  that sitting 2c did not follow ([09](09-s4-keys-and-services.md) §2a). The 34% that end at a def today is a floor.
- **The words on the hard cases**: zustand (C15), `useMutation` (C16). C15 was tried by hand on 2026-12-06 and gives no edge
  ([02](02-the-conditions.md) §1). They are written, and the layer cannot yet read `return.return`
  or `return.param0` ([08](08-s3-values-through-a-library.md) §3 design 2).
- **T3 Code with Effect linked** (S0 §2.1) is not tried. That T3 pins `effect` 4.2.0 is read in its `pnpm-workspace.yaml`.
- **Every size in [02](02-the-conditions.md)** is a text count unless it names a spike.
- **The tripwire with a wrapped def** (the holder's type): where the check reads a def's type today is not looked up.
- **The cost** of `match_stubs` and of `row_at`.
- **Python**: that `decorator_changes_signature` can read rows with no other change; which sentence fits each of the six names.
- **JavaScript without types**, and a package with no `.d.ts`: no declaration, so no row (C24). Not sized.
- **How V-NOC's driver passes files and shows problems**: in the other repository.

## 5. Sources

Read on 2026-12-05 for [01](01-the-idea.md) §5.

- CodeQL, customizing library models for JavaScript: <https://codeql.github.com/docs/codeql-language-guides/customizing-library-models-for-javascript>
- CodeQL, the model editor: <https://codeql.github.com/docs/codeql-for-visual-studio-code/using-the-codeql-model-editor>
- Pysa basics (models, `taint_models_path`, verification): <https://pyre-check.org/docs/pysa-basics/>
- Pysa, a model broken by a signature: <https://github.com/facebook/pyre-check/issues/941> and <https://github.com/facebook/pyre-check/issues/441>
- Clang API notes: <https://llvm.googlesource.com/llvm-project/clang/+/refs/heads/main/docs/APINotes.rst>
- flow-typed, contributing: <https://github.com/flow-typed/flow-typed/blob/main/CONTRIBUTING.md>
- Sorbet RBI files: <https://sorbet.org/docs/rbi> · Tapioca: <https://github.com/Shopify/tapioca>
- The Checker Framework's stub parser: <https://github.com/typetools/stubparser>
- django-stubs: <https://pypi.org/project/django-stubs> · PEP 681: <https://peps.python.org/pep-0681/>
- Clang's BodyFarm: <https://llvm.googlesource.com/llvm-project.git/+/refs/heads/main/clang/lib/Analysis/BodyFarm.cpp>

## 6. How the numbers were made

| Number | How |
|---|---|
| the sizes of [02](02-the-conditions.md) | a throwaway script, 2026-12-05: a regular expression per pattern over every `.ts` / `.tsx` file outside tests, `.d.ts` and `node_modules`. T3 server 1,096 files, T3 web 1,558, V-NOC 383 |
| C13, where a key is bound | a throwaway script, text only: for each `class X extends Context.Service` outside tests, the places that give `X` an implementation (`Layer.effect`, `Layer.succeed`, `Layer.sync`, `provideService`, …), by file |
| the three external names of [03](03-the-design.md) §3.1 | `corpus/bin/cli-w1-4a calls … --graph` on a scratch project with the probe's `effect` linked |
| the `console.log(o)` row of [08](08-s3-values-through-a-library.md) §1 | the same binary on a twelve-line scratch file |
| spike A, spike B, W0 | [`languages/typescript/engine/14-wrapped.md`](../../../languages/typescript/engine/14-wrapped.md), [`13-wrapped-functions/07`](../13-wrapped-functions/07-w0-measure-and-spikes.md) |

The scripts are not in git; they are kept with the session's hand-off notes (folder `stubs/scripts`). S0 replaces them with the
checker's counts.

Back to: [README](README.md)
