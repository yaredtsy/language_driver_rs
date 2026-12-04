# The cost of the layer (the engine side)

What the cost steps (`docs/03-typescript/12-context-layer/14-the-cost.md`) found and measured, step by step. Branch `ts-cost`.

## C1 as built (`562af4f`, `fdb36af`, `348685b`, `3bff0c1`; reviewer 2026-12-03)

- **C1-1** (`562af4f`): `Flows::built` counts the tables `Sem::flow` makes and stores (a memo miss; a hit makes none), for the program's life.
  `Session::tables_built()` reads it (0 with no program). The CLI's `--timing` line says `, tables N` after `graph N ms`: the difference
  across the one `session.graph` call, said only when N > 0, so `--engine-only` prints what it did. Not in `Stats`.
- **C1-2** (`fdb36af`): `Sem::around_of(def, style)` is the one copy of the rule (`around_in`); `Reader::around` calls it. It has `Sem::flow`'s guard
  on an outline index past the outline. `World::around` has a default body that reads the table (the hand-made test worlds); `TypeScript`
  answers from the outline; `Quiet` passes it through. `needs::component` asks `around` before any table; `needs::named` asks `around`, then
  the table. Tests: `around_of_agrees_with_the_table` (every def and the file's own code of `capture-self`, `field-arrow-captures`,
  `capture-two-levels`); `a_top_level_def_named_by_a_callee_gets_no_table` (`tests/fixtures/cost-top-level-named`, `main` at depth 1:
  `top`'s table not built). It failed on C1-1's code (the review's §1.3 holds), and fails when `TypeScript::around` is removed (the
  only failure).
- **C1-3** (`348685b`): three maps on `TypeScript`, filled only when the layer runs: `callees` (`(DefId, site)` →
  `Rc<(Vec<Resolved>, SiteFacts)>`), `fitted` (`(DefId, site, DefId)` → `Fits`), `handed_over` (`DefId` → `Rc<HandOvers>`). `walk::resolve`,
  `walk::members` and `walk::body_of` ask them. `Sem::flow`'s own `handed_over` is unchanged. An answer given while the checker was refused
  would be kept for the request, as the memos of `field_functions` and `static_class_at` keep theirs for the session (6c-4). A refusal is
  a re-entrancy bug that the debug `debug_assert!` already fails on.
- **C1-4** (`3bff0c1`): `rustc-hash` 2.1.3 (already in the lockfile; one dependency edge added) for the layer's maps: `Flows` and
  `Reader::anon_at`, `TypeScript`'s maps, `Keys::seen`, `needs::component`'s `place_of`, `relevance`'s `named`, `handed_not_called`'s set.
  `TypeScript::handed` stays on std: it is iterated, then sorted (`handed_not_called`).
- 605 passed, 13 ignored. Nothing moved: every snapshot, and the `--graph` output of every sample below, byte for byte against
  `corpus/bin/cli-tc5-8`. The new CLI is `corpus/bin/cli-c1`.

**The compiler's `createProgram`** (the coder, release, three fresh runs each; the C1-1 runs were on a loaded machine):

| request | C1-1: graph ms, tables | C1-2 | C1-4 | `--engine-only`, C1-4 |
|---|---|---|---|---|
| whole | 1351–2135, 7,018 | 1550–1572, 6,999 | 1281–1429, 6,999 | 448–640 |
| `--depth 1` | 172–448, 465 | 169–180, 280 | 148–152, 280 | 32 |
| `--depth 3` | 720–1506, 4,188 | 734–884, 3,827 | 635–648, 3,827 | 98–103 |

**The other samples** (reviewer, `cli-tc5-8` against `cli-c1`, `--graph --timing`, three fresh runs each; graphs identical):

| request | `cli-tc5-8` ms | `cli-c1` ms, tables | `--engine-only` ms |
|---|---|---|---|
| V-NOC `Dashboard`, whole | 210–227 | 215–247 (one run 382), 602 | |
| V-NOC `Dashboard`, `--depth 2` | 106–109 | 65–72, 157 | 35 |
| private `main`, whole | 1,150–1,347 | 1,134–1,202, 6,550 | |
| private `main`, `--depth 2` | 209–225 | 160–166, 321 | 66 |
| vscode `TextModel`, whole | 32–33 | 35–41, 243 | |
| vscode `TextModel`, `--depth 2` | 19–22 | 18–30, 73 | 13 |

**What it says.** With a budget, C1-2 removes 40% of the tables at depth 1 on the compiler (465 → 280) and 9% at depth 3. A whole entry
builds nearly the same tables (7,018 → 6,999). Likely because the defs a callee names are mostly walked there anyway; not checked. At a budget the layer still costs
about 4.7x on `createProgram --depth 1` (150 ms against 32), 2x on V-NOC `--depth 2` and 2.5x on the private `--depth 2`. At depth 1 the
compiler still builds 280 tables for one walked body. C2's profile says where that time goes.

## C1's profile: `createProgram --depth 3` (reviewer, 2026-12-03, `cli-c1`)

`/usr/bin/sample` at 1 ms on two fresh runs of `cli-c1 calls … --entry createProgram --depth 3 --timing` (graph 754–782 ms under the sampler,
3,827 tables, frontier 399), parsed into inclusive counts per function (`handoffs/ts-context-layer/profiles/c1-d3-a.txt`, `-b.txt`,
`prof.py`, `edges.py`). Two runs of one request: a shape, not a measure.

| under `calls::graph_within` (1,136 samples) | samples |
|---|---|
| `walk::key_of` | 846 (74%), of which `World::relevant` 768, `captured_of` 26, the callee's own table 23 |
| `Sem::flow` (a table built), all callers | 758 (67%) |
| … from `needs::named`, inside `relevance` → `needs` of a def the callee's table names | 408 |
| … from `Lang::walk`: the walked bodies' own tables | 128 |
| … from `trust::body_counts` (the three counts of TC4 step 3c) | 118 |
| `Reader::read` (inside `Sem::flow`) | 550; `Reader::place` 198, the variables' types 61 |
| `Sem::body` (inside `Sem::flow`; `accessor_declarations` 158) | 183 |
| `trust::body_counts`, all of it | 129 (11%) |
| `eval` (all of it), `this_of_target`, `object_data`, `callee_with_facts` | under 60, 0, 0, 7 |

**What it says.** After C1-2 a table is still built for every **nested** def that a callee's table names, and through `needs::named` for
every nested def those name, and so on. On `createProgram`, whose callees are mostly functions nested in it, `needs` of one callee reaches
many of its siblings. That is the largest single cost of a budgeted request (408 of 1,136), and it is no work done twice: `needs` is
defined over that reach. The rows planned for C2 (one evaluation per site, `this` only when relevant, no clone of an object, the table's
own walks) weigh under 5% together here, as far as names survive inlining. `Reader::read`'s own walks may be inlined into its 121
samples of `from_iter`; not checked. The three counts of `trust::body_counts` cost 11% on a request, for questions that are answered
(D66, D68).

## C-close as built (`59571ca`, `c16ffff`; reviewer 2026-12-04)

**What it is.** (1) The three body notes of TC4 step 3c are gone: `MEMBER_CALL_ON_TRUSTED`, `THIS_WRITTEN_OUTSIDE_CLASS`,
`MODULE_OBJECT_SHARED`, `trust::BodyCounts` / `body_counts`, their call in `TypeScript::walk` (the `Caps::OBJECTS` block), and the two
tests that read only them (`trust.rs` `the_counts_of_a_body` with its helper, `calls/keyed.rs`
`the_trust_counters_are_said_once_per_body_and_only_with_objects`). `Flow::this_uses` and `trust::uses_trusted` stay: `eval.rs` reads
them; only the doc comment that said otherwise changed. `tests/context.rs` `the_counters_of_the_object_rows` checks
`key_slot_objects_two_or_more` alone. (2) `typescript-cli calls … --repeat N` (1 and up, default 1) asks the same request N times of one
`Session`; every later graph must equal the first (else exit 1); with `--timing` each later request prints
`again <i>: graph <ms> ms, tables <k>`. The first line's `graph` time is read after the tree is drawn, as before; the `again` times are
the graph call alone, so compare the two with `--graph` (nothing drawn). Tests: `crates/typescript-cli/tests/repeat.rs` (5).

**Reviewer:** 608 passed, 13 ignored (605 before, less the two removed tests, plus the five of `repeat.rs`); the policy and context
tests again after `policy.md` lost the counters' text. No answer moved: `--graph` of `cli-c1` and `cli-c-close` with the `language`
block taken out is identical on V-NOC `Dashboard` (whole, `--depth 2`), `TaskDetailPanel`, and the private `main` (whole,
`--depth 2`), and on the coder's compiler (whole, `--depth 3`) and vscode `TextModel`; the `language` blocks differ only by the dropped
keys (`this_written_outside_class` was said only on the compiler, 2).

**The cost.** Release, a fresh process per cold request, three runs (the machine was loaded, load average 4.5–7):

| Request | `cli-c1` | `cli-c-close` cold | tables | warm (`--repeat 3`, the 2nd and 3rd) |
|---|---|---|---|---|
| compiler `createProgram`, whole (coder) | 1,266–1,421 ms | 1,252–1,328 ms | 6,999 → 6,998 | 324–335 ms, 0 tables |
| compiler, `--depth 3` (coder) | 650–690 ms | 619–646 ms | 3,827 → 3,314 | 21–25 ms, 0 tables |
| compiler, `--depth 1` (coder) | 164–176 ms | 136–158 ms | 280 → 243 | not measured |
| V-NOC `Dashboard`, whole | 220–254 ms | 217–252 ms | 602 → 589 | 14–15 ms, 0 tables |
| V-NOC `Dashboard`, `--depth 2` | 68 ms | 67–70 ms | 157 → 150 | 1–3 ms, 0 tables |
| private `main`, whole | 1,126–1,173 ms | 1,148–1,241 ms | 6,550 → 6,374 | 206–242 ms, 0 tables |
| private `main`, `--depth 2` | 149–182 ms | 149–152 ms | 321 → 317 | 3–4 ms, 0 tables |

- **The 11% of C1's profile does not show as time** on a whole request or at a depth, within the noise of this machine; it shows at
  the compiler's `--depth 1` (about 15%). What it did save is **tables**: `body_counts` asked `World::flow` for the exported rows of
  other files, which built tables nothing else needed (13% of them at the compiler's `--depth 3` and `--depth 1`).
- **A warm request builds no table** (every `again` line says 0): the tables are kept by the session's program. Its time is a
  quarter or less of the cold one on a whole request (compiler 26%, private 19%, V-NOC 6%) and a few milliseconds at a depth (V-NOC
  `--depth 2` 1–3 ms against 68). **So the cost of a request is the tables the first request builds**; a driver that keeps its
  `Session` pays it once per program. TC6's cost design (C4 folded into its first step) starts from this.
