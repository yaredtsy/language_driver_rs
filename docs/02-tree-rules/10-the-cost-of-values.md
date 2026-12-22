# Note: the cost of values, what is computed for nothing, and the ways out (later, every language)

```
the cost of values
├── 1. what was measured ─────────── a whole tree is fine; a small request in a recursive area is not
├── 2. how one small request becomes 1,900 walks
├── 3. the issues ────────────────── I1 … I7, each with where it is in the code
├── 4. the ways out ──────────────── A two questions · B a memo that outlives a request · C rounds by reader
│                                    D keep a row's site · E counts where drawn
├── 5. each language
├── 6. the order, and the proof of each step
└── 7. not checked
```

Status: **written 2026-12-12 for later. Nothing here is built, and nothing is scheduled.** The owner chose to keep the cost in TC6
(D92: the cap is 256, the round that does not settle is fixed, asks are not made demand-driven), and then: "i am going to focus on finish
the ts then we will do the optimization for all later". This note keeps what was found, so the later step starts from it.

Read for it, at `3dd705a`: `core/analyzer-core/src/solve/engine.rs`; TypeScript's `eval.rs` (`call_value`, `row_of`, `solve`), `walk.rs`
(`Walking`, `body_of`, `resolve`, `key_of`), `calls.rs` (`Lang::walk`, `count`), `session.rs`; the `session.rs` of Rust and Bend; Python's
`interp/solver.rs` and `interp/mod.rs`. The numbers of §1 that are mine were run with the dev-profile `typescript-cli` of that commit
(**cap 64**, before D92) on the TypeScript compiler's `src/compiler`. The sweep's numbers are the supervisor's
([`09-return-values.md`](09-return-values.md) §11.3).

## 1. What was measured

The sweep (every def an entry, depth 1, layer on): the compiler 2.9 s → 93 s, 12,214 walks → 2,396,224; vscode 96 s → 137 s. About 92%
of the compiler's asks end as data or unknown.

One request at a time, entry `createTypeChecker.<locals>.getTypeOfSymbol` (`checker.ts`). "Again" is the same request a second time in
one session (`--repeat 2`): the tables are kept, the solver is not.

| request | contexts drawn | bodies walked | graph, first | graph, again |
|---|---|---|---|---|
| depth 1, `--engine-only` | 11 | 1 | 11 ms | |
| depth 1, layer, return values off (`TS_PROBE_NO_RETURNS`) | 11 | 1 | 912 ms (2,320 tables) | 0 ms |
| depth 1, layer | 11 | **1,935** | 922 ms (3,164 tables) | **64 ms** |
| depth 3, layer | 225 | 1,964 (41 reused) | 874 ms | |
| whole tree, layer, return values off | 4,916 | 4,916 | 1,241 ms (4,171 tables) | |
| whole tree, layer | 4,930 | 6,113 (3,016 reused) | 1,254 ms | 204 ms |

`getPropertyOfType`, depth 1: 7 drawn, 1,769 walked, again 51 ms. `createScanner`, depth 1: 31 drawn, 2 walked, again 0 ms.

What it says:

- **A whole tree pays little**: 24% more walks, and no time that shows beside the tables. **Not always** (2026-12-22): `createProgram`, whole,
  at cap 256, walks 10,885 → 22,409 bodies and takes 1.7 s → 3.2 s, and 0.46 s → 1.9 s when asked again (`languages/typescript/engine/16-tc6.md`).
- **A small request inside a large recursive area pays for the whole area**: about 1,800 bodies walked to draw 7 to 11.
- **Outside such an area nothing changed.**
- The sweep is 12,219 small requests, each with a new solver. It shows only the second case, about 1,100 times: 1,142 groups of 100
  members or more, at about 2,000 walks each, is the 2.38 M value walks.
- With the cap at 256 the supervisor measured about twice the value walks on the compiler (4.67 M) and nothing cut.

The first request's 0.9 s is the tables (`Sem::flow` of 2,320 defs, built with return values off too). That cost is older than TC6 and
has its own plan ([`../03-typescript/12-context-layer/14-the-cost.md`](../03-typescript/12-context-layer/14-the-cost.md)); it is not this note's.

## 2. How one small request becomes 1,900 walks

`getTypeOfSymbol` makes ten calls of plain names. No value can change any of its edges. What happens today:

1. The breadth-first loop walks it. `walk::body` resolves **every** site and makes the key of every callee (`resolve`, `key_of`).
2. A key reads an argument, the argument reads a variable, and the first read of a variable solves **every** variable of the body
   (`eval::solve`, through `row_of`). A row `const flags = getCheckFlags(symbol)` is a call, so its value is asked (`call_value`,
   `World::returns`).
3. After the sites, `Lang::walk` evaluates the body's own return value (`returned`), in every walk. `return getTypeOfAlias(symbol)` asks.
4. Each ask walks the callee, and that walk does 1 to 3 again, for all of its sites, rows and returns.
5. The checker's functions return each other's results, so the walks meet themselves: a group of hundreds of members, walked again
   round after round until nothing changes.
6. The request ends and the solver is dropped. The next request starts at 1.

## 3. The issues

| | Issue | Where | Seen as |
|---|---|---|---|
| I1 | **Values nobody reads are computed.** Every row of a body is solved at the first read of any; every walk evaluates its return value, asked for or not | `eval.rs` `row_of` → `solve`; `calls.rs` `Lang::walk` → `returned` | variable rows and returned expressions are 85% of the compiler's asks (§11.3) |
| I2 | **A walk made for a value does the whole body.** Every site is resolved and every key made before the return is read; only what a `return` reads is needed | `walk.rs` `body_of`; `engine.rs` `walk_new` (one `Lang::walk` for both uses) | "an argument bound into a key" and "a site's callee" asks inside value walks |
| I3 | **Nothing lives past a request.** A session keeps the project and its tables; each request builds a new solver, and the language's key table with it | the `session.rs` of TypeScript, Rust and Bend: "a request builds its `Solver` fresh"; Python `interp/mod.rs` | the same request again: 64 ms again |
| I4 | **A round walks every member**, also one that read nothing that changed; and the last round only confirms | `engine.rs` `group`: `for &m in &members.clone()` | groups of 620 to 704 members, up to 8 rounds |
| I5 | **A site read from a row is resolved in `solve` and thrown away**, then resolved again when the rows are settled | `walk.rs` `call_targets`: "nothing is kept" while `env.solving` | CPU in a walk, not walks |
| I6 | **Counts of bodies that are not in the graph.** `Lang::count` runs for every summary that becomes final, value walks included | `engine.rs` `finalize` | the depth-1 request above prints `function_typed_value` 150 and 274 defs handed over and not called, for 10 call edges and 0 unresolved |
| I7 | **A mark for a cut no edge reads.** The entry above was `[Incomplete]`, `MaxNesting 1`, for a cut 64 walks away (at cap 64) | a cut read anywhere under an ask marks the asker | goes with I1: a walk that does not ask reads no cut |

I6 and I7 are not about speed. I6 is a number that is wrong for a request with a budget (rule 8: the count is what the edges say), and
E of §4 can be done alone, at any time.

## 4. The ways out

### A. Two questions, two answers (I1, I2, I7)

A walk has two readers: the drawing wants the **sites**, an asker wants the **value**. Today one `Lang::walk` gives both, always.

| | A1: one walk, told why | A2: two walks |
|---|---|---|
| the shape in core | `walk(…, want)`: `Sites` from the breadth-first loop, `Value` from an ask. The summary's value may be "not computed" | `Lang::walk` gives the sites; a new `Lang::value` gives the value. Two memo tables |
| a value walk reads | the whole body, and the return | **only the returns and what they read** |
| a drawn context asked for its value later | walked again with `Value` | `value` is asked; the sites stay |
| the rounds compare | values and sites | values only: nobody asks for sites, so a sites walk is never in a cycle |
| I6 (counts) | still to solve | falls out: only a sites walk counts, and it is always drawn |
| against | the same change in core as A2, for half of the gain (I2 stays) | a body that is drawn **and** asked is read twice, the second time only along its returns; evaluations for a value must be quiet (TypeScript has `Quiet` for the rounds of `solve`) |

Both need the language's side: **a value is computed when something reads it.** Four places read one:

| reader | example |
|---|---|
| the callee of a site | `pick().write()` |
| an argument bound into a key (the parameter is relevant and may hold a function) | `run(makeHandler())` |
| what a hand-over captures | `button.on(save)` |
| a `return`, when the walk is for a value | `return pick()` |

In TypeScript that is `solve` by need: it already splits the rows into components by who reads whom (`components(&reads)`); solve only
the components the row that is read can reach, and keep them. No new algorithm, the same one on fewer rows.

**Recommended: A2.** A1 needs every `impl Lang` touched as well, and leaves the cost of a value at "the whole body". This is against
[`09`](09-return-values.md) §3's "a body walked once", so it is a decision of its own, taken with the measure of §6.

> **🦀 Rust note: a method with a default.** `Lang::value` can be added without breaking a language that has no values: a trait method
> may have a body in the trait (`fn value(&self, …) -> … { … }`), and an `impl` that does not write it gets that body. Core's toys, Rust and
> Bend would get one line or none.

### B. A memo that outlives a request (I3)

The tables already live in the session. Summaries do not, because a `Solver` borrows the project and a struct cannot hold a borrow of
its own field. Two ways:

| | B1: the solver in the session | B2: a memo in stable form |
|---|---|---|
| what is kept | the `Solver` and the language (its key, object and capture tables: a `KeyId` is a number into them) | values (and maybe sites) written with ids that mean the same in every request: the def's stable id and the key's digest |
| the borrow | a struct that borrows from itself: a crate for it (`self_cell`, `ouroboros`; neither is in a lockfile today), or the solver takes the project as an argument of each call instead of holding it | none: the memo owns its data |
| a value read back | as it is | must be made of this request's ids again. TypeScript writes a key in stable form for its digest (`key.rs`, `canon`); whether a `Value` can be read back from that form is `[check]` |
| when a file changes | drop it all when `refresh` reopened the project. Finer (per file) only if measured to matter | the same |

Whichever: a cut summary is never kept (today's rule); a budget counts contexts **read**, walked or reused, so a warm memo gives the same
graph (the rule is already there: `Budget::max_contexts`). **Measure after A**: A may leave little to keep. No recommendation between B1
and B2 before a spike.

### C. Rounds by reader (I4)

Record, for each member of a group, the members its last walk read. Walk a member again only when one of those changed in the last
round, or it joined. A walk is a function of what it read, so a member that read nothing new gives the same summary: the answers do not
change, and the round that only confirms disappears. Core only. Proof: the reference test of `solve/value_tests.rs` (20,000 programs
against "walk everything until nothing changes") stays equal, and a counter shows fewer walks on the rings. With A2 the members are
value walks only, which are cheaper, so measure C after A.

### D. Keep a row's site (I5)

For a row that is alone in its component, every row its site reads is settled when it is evaluated, so the resolution made inside
`solve` is the final one: keep it. TypeScript only, small. `[check]` that the reads of a row include the reads of its site's callee and
arguments (`reads_of_row`), or the claim is false.

### E. Counts where drawn (I6): built, `9a85a314`

The solver calls `Lang::count` when the breadth-first loop **draws** a context, not when a summary becomes final. Cuts are already
counted that way (`09` §6). A request with a budget then reports only what its graph holds. It changes numbers in `Stats.language` for
requests with a budget, and no edge. It does not wait for A (A2 would give it for free).

## 5. Each language

| | TypeScript | Rust | Bend | Python |
|---|---|---|---|---|
| has values across calls | since TC6 | not yet (RC4) | yes, its own worklist beside core's solver | yes, its own solver (not `Lang`) |
| I1, I2 | as above | none yet: **RC4 should be written by need from its first step** | not checked | not the same shape: a walk executes the body, so every call in it is applied to find its edges. Not checked what a small request costs |
| I3 | a new solver per request | the same | the same | a new `Solver` per call (`interp/mod.rs`); no session type in the crate |
| I4 | core's rounds | core's, when it has values | none: a reader list per cell (`09` §2) | its rounds replay every member too (`resolve_group`) |
| what A means | `solve` by need; `value` beside `walk` | one line until RC4 | one line, or its worklist moved onto the handle (`09` §9, still open) | nothing: not `Lang` |
| what B means | the session keeps a memo | the same | the same | its own design |

So the step for "all languages" is A's shape in core and B. C is core. D and E are TypeScript's and core's.

## 6. The order, and the proof of each step

| # | Step | Proof |
|---|---|---|
| 0 | **The measure first**: for the sweep's entries, bodies walked per request (median, 95th, largest) and the same for a set of real requests at depth 1 to 3, in a release build. The sweep's total hides that most entries cost nothing | the numbers, in `languages/typescript/engine/` |
| 1 | E, counts where drawn (may be done before the others, alone: **done** as TC6 step 9b, `9a85a314`, 2026-12-22) | no edge moves; the depth-1 request above counts what its 10 edges say |
| 2 | A: the decision between A1 and A2, then core, then TypeScript | identical edges on the four projects; `getTypeOfSymbol` at depth 1 walks 1 body; step 0's numbers again |
| 3 | the cap again: with A the webs shrink, so measure the deepest stack before keeping 256 | the measure; a chain as deep as the cap in `tests/stack.rs` (124 is the deepest ever run) |
| 4 | C, D | the reference test equal; fewer walks, same graphs |
| 5 | B, if step 0's numbers after 2 to 4 still ask for it, **or for step 6 below**: a spike for B1 against B2 first | the same request again costs what a memo lookup costs; a file change gives the graph of a cold request |
| 6 | **Module values back on** (D93): TypeScript's `Caps::FILES` joins `Caps::BUILT` | the sweeps of [`09`](09-return-values.md) §11.6 again, and the **first** request of a session measured apart from the next ones; the three `module-*` rows flip to the answers `snapshots/context/files-on.txt` holds. The one step here that moves edges |

Steps 0 to 5 end with the same graphs as before them: they are cost steps, and a moved edge is a stop.

## 7. Not checked

- No step of §4 was built or run: "1 body" for `getTypeOfSymbol` is what the code should do by the reasoning of A, not a measure.
- My single requests ran at cap 64, in a dev profile; no release numbers.
- Bend's `eval.rs` was not read for I1 and I2. Python's cost for a small request was not measured.
- Whether a TypeScript `Value` can be rebuilt from its stable form (B2).
- Whether the driver's real requests are small (depth 1 to 3) or whole trees: it decides how much of this matters, and is the owner's to say.
