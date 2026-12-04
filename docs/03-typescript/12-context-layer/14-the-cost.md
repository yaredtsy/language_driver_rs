# 03.12.14 The cost of the layer (after `typescript-v0.4.0`)

```
the cost
├── 1. why ──────────────── one request pays 4–6x at a depth budget; the sweep hides it
├── 2. the order ────────── C1 · C2 · C3 (6d) · C4 · C5, then the review's §6 before TC6
├── 3. C1  work done twice, part 1 ── a counter, `around` without a table, three memos, the hasher
├── 4. C2  work done twice, part 2 ── designed from C1's numbers
└── 5. the rule for every cost step
```

Written 2026-12-03, after the tag `typescript-v0.4.0` (the owner's, on the merge `a223e90`). The findings this file acts on are in
[`13-review-before-the-tag.md`](13-review-before-the-tag.md) (§1, §2, §5, §8); the numbers so far are in
`languages/typescript/engine/12-tc5.md` ("One request with a budget"). Branch `ts-cost`.

## 1. Why

A driver asks for one entry, often with a depth. One such request with the layer pays 3.8x–6x the engine alone (the review's §1.2:
`createProgram --depth 1` 38 → 187 ms, `--depth 3` 151 → 904 ms; V-NOC `Dashboard --depth 2` 33 → 124 ms). The sweep at depth 1 shows
1.2x–1.9x because every table there is built once and shared by every def. The reading of why (§1.3): to make the key of a call, the walk
builds the callee's table, then asks `relevant`, which asks `needs` of **every def the callee's table names**, and `needs::component` builds
the table of each of those just to read `around`. So one walked body builds tables two levels out, and the budget then cuts those defs
without walking them.

The owner's order (2026-12-02): tag first, the cost in the next release, TC6 after. Nothing here changes an answer.

## 2. The order

| step | what | moves | size |
|---|---|---|---|
| **C1** | the review's §5, part 1: a counter of tables built; `around` from the outline (no table to learn that a def is not nested); per-request memos of three engine answers; the layer's maps on `rustc-hash` | no edge, no counter (the new count is not in `Stats`) | S–M |
| **C2** | §5, part 2: one site's receiver and callee evaluated once per walk; `this` worked out only when relevant; `object_data` without a clone; the table's reading (the def's tree walked once; one symbol lookup per name). Designed after C1's numbers and a profile | no edge; counters that count evaluations may fall (review §2, last paragraph) | M |
| **C3** | the measure (old step 6d): single requests whole and at `--depth 1`, `2`, `3`, layer off and on, on the four projects; tables built against bodies walked; the tables' bytes against what the checker keeps | numbers only | S |
| **C4** | no full table for a def that is not walked (design). One direction needs the owner's yes: a def the budget cuts gets the open key (the frontier's node names change) | to decide | M–L |
| **C5** | measure again; only then decide lazy sites and lazy variable types (the review's §2 says why not first) | — | — |

Then, before TC6: the review's §6 (one visitor for "what is inside an expression"; `resolve_from_env` as one function with one add-beside
block). Owed beside them: vscode's never-fewer-edges compare and single-request cost.

The review put §5 as one step. It is two here: eleven rows of different kinds do not fit one sitting, and the rows that read the table
(C2) are worth designing only once C1's counter says how many tables a request still builds.

## 3. C1: work done twice, part 1

Four commits. **Nothing may move**: every test, every snapshot, and the `--graph` output of the samples byte for byte (counters included:
none of the four commits changes how often anything is evaluated in a walked body).

**C1-1, the counter.** `Sem` counts the tables it makes (`Sem::flow`, a memo miss that stores a table). `Session::tables_built()` gives
the running total; the CLI's `--timing` line adds `, tables N` (this request's difference) when N > 0. Not in `Stats`: a count of cost,
not of the answer, and every layer-on `Stats` would move.

**C1-2, `around` without a table.** `Flow::around` (the nearest def of the outline whose node holds the def's node) is a fact of the
outline; reading it needs no checker and no table. `Sem::around_of(def, style)` computes it, and `Reader::around` calls it (one function,
so the two cannot drift). `World` gains `around(def) -> Option<DefId>`, with a default body that reads the table (`flow(def)` then
`.around`), so the test worlds keep working; `TypeScript` answers from `Sem::around_of`; `Quiet` passes it through. Used in:

- `needs::component`: a def that is not nested returns its empty set **before** asking for its table (today the table is built first);
- `needs::named`: a handle is kept when `world.around(h).is_some()` **and** `world.flow(h).is_some()` (the table is built only for the
  nested ones, which the component expands anyway).

`walk::replaced`'s `class_of` keeps reading the table: it runs only on a receiver with known instances, and with no table it says `None`
today. Equal by construction: where a table exists its `around` is `Sem::around_of`; where none exists both paths give the empty set.

**C1-3, three engine answers kept per request.** Each is a fact of the program, asked again at every context of the same def (10,637
walks for 6,949 defs on `createProgram`). `TypeScript` keeps, **only when the layer runs** (with it off a def is walked once, and a memo
would only hold memory):

- `callee_with_facts(f, site)`, by `(DefId, site index)`, as `Rc<(Vec<Resolved<'p>>, SiteFacts)>`;
- `fits(f, site, target)`, by `(DefId, site index, DefId)`;
- `handed_over(f)`, by `DefId`, as `Rc<HandOvers<'p>>` (`walk::body_of`).

The memo is in `TypeScript`, not in `Sem`: the answers hold `Func<'p>`, which a `Sem` cannot keep, and a request is the life of a walk.
The counters these answers feed (`outside_root`, the `function_typed` origin, a getter result, hand-overs) are noted by the walk from the
answer, so they do not move.

**C1-4, the hasher.** The layer's maps keyed by numbers and pointers use `rustc_hash::FxHashMap` / `FxHashSet` (`rustc-hash` 2.1.3 is in
the lockfile; added to the workspace's dependencies): `sem/flow.rs` (`Flows`, `Reader::anon_at`), the maps of `TypeScript` in `calls.rs`
(C1-3's included), `key.rs` (`seen`), `needs.rs` (`place_of`), `relevance.rs` (`named`). Not test code, not `sem/mod.rs` (layer 1's).
No map is iterated into output (rule 9), so the order of a hasher is never seen.

**Proof.** The workspace (603 + the new tests); the `--graph` output of the release CLI against `corpus/bin/cli-tc5-8` on the compiler's
`createProgram` whole, `--depth 1`, `--depth 3`, and with `--engine-only`: identical; `--timing` (three runs each) and `tables N` after
C1-1 (the baseline), after C1-2, after C1-4. The manager runs V-NOC, the private project and vscode.

**Tests.** `around_of` agrees with `Flow::around` for every def of the fixtures that have nested defs; a request on a fixture where a
callee names a top-level def, at `--depth 1`, does not build that def's table after C1-2 (and does before: shown on C1-1); a mutation that
makes `TypeScript::around` read the table fails it.

**C1 as built** (`562af4f`, `fdb36af`, `348685b`, `3bff0c1`; reviewed 2026-12-03; `languages/typescript/engine/13-cost.md`). As decided,
with one map left on std: `TypeScript::handed` is iterated, then sorted, so the hasher stays. Nothing moved (605 passed; the graphs of
the compiler and of V-NOC, the private project and vscode byte for byte). At depth 1, `createProgram` builds 280 tables instead of 465, in
148–152 ms instead of about 187. At depth 2, V-NOC `Dashboard` takes 65–72 ms instead of 106–109, and the private `main` 160–166 instead
of 209–225. The engine alone: 32, 35, 66.

**C1's profile changes the order** (`engine/13-cost.md`, "C1's profile"). On `createProgram --depth 3`, C2's rows weigh under 5%
together. The tables of nested defs that `needs` reaches from a callee weigh 36%, and the three counts of `trust::body_counts` 11%. So
C2 waits (its rows stay below, to be built only if a later profile shows them). The next step is C4, designed first. One of two
directions, to be chosen by the owner:

- **C4-light: `needs` without the full table.** What a nested def needs is the outer variables it reads, and what the nested defs it names
  need. That is a reading of names and symbols, with no site, no type of a variable and no hand-over. A light reading per def replaces
  `world.flow` in `needs::component` and `needs::named`. No answer changes (the full table and the light one must give the same `needs` on
  every fixture and sample). It helps whole requests too.
- **C4-frontier: the open key for a call the budget will cut.** Core's solver knows, when it walks a body at depth `d`, that its callees
  are at `d + 1`. When that is the budget, `key_of` is not needed: the callee is not walked, and D63 already continues a cut def from its
  def. A core change (the solver tells the walk; Rust and Bend keep their tests green), and the frontier's nodes lose their digests: the
  owner's yes. A hole to design first: a callee whose precise context another path already walks would get an edge to the open,
  unwalked node instead.

Beside either: the three counts of `trust::body_counts` (`member_call_on_trusted`, `this_written_outside_class`, `module_object_shared`)
answered Q-TC9 and N5. Whether to keep them is the owner's (they are in `Stats`).

**Decided by the owner (2026-12-04): close the cost branch small, park C4.** The order of the work after it: wrapped functions (W0,
then W1 + W1b and a tag; `docs/03-typescript/13-wrapped-functions/06-recommendation.md`), then TC6 with the cost design folded into
its first step.

- **C-close, the last cost step** (**done** 2026-12-04: `59571ca`, `c16ffff`; the warm request is asked with `typescript-cli calls … --repeat N`; numbers in `languages/typescript/engine/13-cost.md`, "C-close as built"): (1) drop the three counts of `trust::body_counts` (`member_call_on_trusted`,
  `this_written_outside_class`, `module_object_shared`), with `body_counts` and its call in `Lang::walk` if nothing else reads them.
  Their questions are answered (D66, D68), and they cost 11% of a budgeted request. `policy.md` "Reasons and counters" and the release
  notes say so. (2) Measure a **warm** request: the second request in the same `Session`, after the first has built the tables, on the
  samples whole and at a depth. The CLI makes one request per process, so the measure needs a way to ask twice (a CLI flag or a test that
  times it); to decide when prompted.
- **C4 parked**, with what the probe (C1's profile) found. A budgeted request's time is the keys of its calls (74%). Within that, the
  tables of nested defs that `needs` reaches from a callee through `needs::named` (36%) are no work done twice: `needs` is defined over
  that reach. The two directions above stand, unchosen: C4-light (a reading of names and symbols for `needs`, no answer change) and
  C4-frontier (the open key for a call the budget cuts: a core change, renamed frontier nodes, and the hole that a precise context walked
  on another path would lose its edge). TC6's first step takes the cost design up again (TC6 adds return values to what a table holds,
  so it changes what a light reading must read).

## 4. C2: work done twice, part 2 (waits: C1's profile weighs it under 5%)

Designed after C1 (its counter, and a profile of `createProgram --depth 3` at C1's head). Its rows, from the review's §5:

- one site's callee and receiver are evaluated up to three times (`replaced`, `this_of_target` per target, `field_replaced`,
  `resolve_from_env`): once per walk of a site;
- `this` of a call is worked out (`keyed` → `this_of_target`, which may ask the checker for a static class) and then dropped by `key_of`
  when the callee's `this` is not relevant: worked out only when it is;
- `World::object_data` clones an object's members at every read;
- the table's reading: the def's tree walked four times after the `Collector`'s walk (`written_identifiers`, `declarations`,
  `referenced_identifiers`, `this_uses`); one identifier's symbol looked up by `param_index`, `functions_named`, `classes_named` and
  `var_of`; a nested def's code walked again by each def around it.

Kept out, and why: `site_reads_many_sources` (the D67 counter) scans the table's expressions only, with no checker and no evaluation; the
table's own `handed_over` call in `Sem::flow` (once per table; C1-3 removes the per-context repeats).

## 5. The rule for every cost step

- **Never an answer.** The edges of the samples byte for byte; a step that may move counters says which, and why, before it is built.
- **A number written here was run**, with the binary named. Each request is a fresh process; three runs, the range written.
- **One cargo command at a time** on this machine (8 GB); release builds only where a step's proof asks, and `target/` cleaned after.
