# 04.04.07 RS6: what is left of layer 1 after `rust-v0.1.0`

```
RS6
├── 1. where this comes from
├── 2. the order
├── 3. RS6-1  who owns a marker
├── 4. RS6-2  the stack
├── 5. RS6-3  calls that are written as something else       (Q-RS10)
├── 6. RS6-4  the code that sets up a static
├── 7. RS6-5  a sweep that compares two builds
├── 8. later: wrappers, a function a library made
└── 9. what was compared and is the same
```

## 1. Where this comes from

Rust's code was last changed for its own sake on 2026-11-20 (`fe29721`, then the CI fixes) and tagged on 2026-11-23. TypeScript kept
moving. On 2026-12-22 the two were compared **by reading**: `core/`, both policy tables, both public APIs, both sessions, both lists of
tests. **Nothing was built or run**, so each gap below is a claim about code that was read, and each step starts by making its test
fail.

Not in this file, and still open for layer 1:

| | Where |
|---|---|
| an `impl` block is a def (D74) | [RS1 §9](02-rs1-outline.md), built, in `rust-v0.2.0` |
| `refresh` equals a new session; the cost of a saved file by kind of edit | [RS5 §8](06-rs5-driver-needs.md), proposed |
| the `Cargo.toml` reader against `cargo metadata` | [RS3 §9](04-rs3-project.md), proposed |
| the user's choice of the `cfg` set (D48) | [RS3 §3](04-rs3-project.md), later |

## 2. The order

| Order | Step | Why there |
|---|---|---|
| 1 | RS1 step 7 (D74) | adds a kind of def, and its names freeze at the next tag |
| 2 | RS6-1, who owns a marker | one field; the driver needs it for its first version |
| 3 | RS6-2, the stack | the driver must know the number before it makes its first thread |
| | **tag `rust-v0.2.0`** ✅ (`81489ed2`, 2026-12-22), then `drivers/rust` in `vnoc` | |
| 4 | RS5 step 7, `refresh` equals a new session | one assertion in an existing helper |
| 5 | RS6-3 and RS6-4, the counts | they change `Stats.language`, not a tree |
| 6 | RS6-5, the sweep | RC0 and every RC phase is measured with it |
| | RC0 ([the context layer](../05-context-layer/02-rc0-spikes.md)) | |

RS5 step 8 and RS3 step 8 have no place in the line: they are measures, done when a machine and a real project are at hand.

**Before any of it is merged with `ts-tc6`:** that branch changed `core/`'s solver and, to fit it, `rust-analysis` (`calls.rs`, `walk.rs`;
`ae84351`). Rust's suite was green after TC6 step 2 (257 passed, [`02-tree-rules/09`](../../02-tree-rules/09-return-values.md) §11);
`core/` changed again in step 5 (`336bc6d`, `2f7dd04`) and no Rust run after that is written down. Run it before the merge.

## 3. RS6-1: who owns a marker

Two defs of one file can carry one marker; the first in source order owns it (D34). TypeScript tells the driver which
(`DefMatch::owns_marker`, its H9), so an editor can say "`ID: SAME` is here, but `a` owns it". Rust computes the same fact
(`FileDefs::owns_marker` in `sem/bridge.rs`) and drops it on the way out: `DefMatch` has `marker` only.

| Do | Proof |
|---|---|
| `DefMatch` gains `pub owns_marker: bool` (additive: it is `#[non_exhaustive]`), filled from `FileDefs`. `rust-cli calls --id` takes the owner, as `typescript-cli` does: today it takes the first match of the name that carries the marker, owner or not (`choose_def`) | the twins of row `duplicate-marker` (`policy`, `src/lib.rs`): `true` for the first, `false` for the second; `false` for a def with no marker. In `rust-cli`: `--id SAME` with the second def's name is no match |

## 4. RS6-2: the stack

> **🦀 Rust note: why a stack overflow is worse than a panic.** A panic unwinds: a thread's edge can catch it and answer "error". An
> overflow touches the guard page and the **process aborts**. A driver that overflows on one file is gone for every file.

TypeScript measured it (its H7): 10,000 levels abort on the 2 MiB that `std::thread::spawn` gives, a method chain needs 8 MiB, and the
driver is told 32 MiB. Rust has no such test and no number. Our own walks over a body are loops (`collect_body` in `rust-syntax`,
`Walk::node` in `sites.rs`), so they are not the risk. The engine's parser, its lowering of a body and its type inference recurse on
nesting, and so does dropping a deep tree; which one goes first is not known. rust-analyzer's parser may also refuse a file past a
limit of its own **[check]**: then the answer is a syntax error, not an abort, and that is a pass.

| Do | Proof |
|---|---|
| `tests/stack.rs` in `rust-syntax` (outline alone) and in `rust-analysis` (outline and a call graph), as TypeScript's: a `+` chain of 10,000 terms and a method chain of 10,000 calls, written when the test runs, on a thread of `DRIVER_STACK`; `RS_STACK_KB=<n>` for another size | green at the chosen size; at 2 MiB at least one aborts, or the report says that none does. **[measure]** the smallest size that passes in a release build, in `ENGINE.md`, and the driver's number: four times the larger |

The session's **priming** (RS5 step 5b) runs engine queries too. **[check]** on which threads: a pool the engine makes has its own stack
size, and the driver's number does not reach it.

## 5. RS6-3: calls that are written as something else

`a + b`, `a[i]`, `*p`, `?`, `for`, auto-deref and a value going out of scope can each run a function of the project. Row `operators`
says they are not sites (RS-M6), and gives the reason: shown one by one they would bury the tree. That stands. What is missing is the
other half of rule 8: **nothing counts them**, so a tree of code built on `impl Add` or `impl Drop` looks complete and is not.

TypeScript's nearest case is the getter: `a.b` can run a function, the engine names it, and it is drawn (D8). Python, read the same
day, draws no operator and counts none.

What the engine can name at the pin (`ra_ap_hir` 0.0.358, `Semantics`; read, not run):

| Written | Who names the function | Countable now |
|---|---|---|
| `a + b`, `a == b`, `a += b` | `resolve_bin_expr` | yes |
| `-a`, `!a`, `*p` | `resolve_prefix_expr` | yes |
| `a[i]` | `resolve_index_expr` | yes |
| `x?` | `resolve_try_expr` gives `Try::branch`, which is `std`'s for `Result` and `Option`. The project's code there is the **conversion of the error** (`impl From<A> for MyError`), and that it does not name | no **[check]**: from the two error types, through the impl lookup of S-RC2 |
| `for x in it` | nothing: `into_iter` and `next` have no resolver of their own | no **[check]**: the same lookup, on the type of `it` |
| auto-deref in `a.m()` | `expr_adjustments` says *that* an overloaded deref ran (`OverloadedDeref`), not which function | the fact, yes |
| a value going out of scope | nothing for a place in the text. The engine's MIR has a `Drop` step | no; S-RC4 looks at MIR |

**The step.** Count the first three rows when the function found is **project code with a body**, one note per kind:
`uncovered_operator`, `uncovered_index`, `uncovered_deref` (`*p` and the adjustment together). The prefix is TypeScript's. An operator on
a number resolves to `core`, so it is not counted. A **derived** operator (`#[derive(PartialEq)]`, then `a == b`) has no body to walk
and is not counted either. A macro's own body follows the site rules (D30). The three rows that cannot be counted yet are named in
`policy.md` as **not counted**, each with a fixture that pins today's answer, so the hole is written down.

`Breakdown` prints only the keys it knows by name, so a new note would be in `Stats.language` and in no printed line. TypeScript had
this fault too ([`10-review-fixes.md`](../../03-typescript/10-review-fixes.md) §1, finding 8). Fix it in the same step: every `uncovered_*` key is
read by its prefix, as `typescript-analysis` does, and any other key with no label of its own is printed as it is.

| Do | Proof |
|---|---|
| 1. the fixtures at today's behaviour: one def per row of the table | the trees, and no note |
| 2. the notes; `Breakdown` | the same trees, byte for byte; each countable def has its note; an operator on integers and a derived one have none |
| 3. **[measure]** the notes on `core/`, terminusdb and ruff, with their share of all sites | in `ENGINE.md`: it is the number Q-RS10 waits for |

**Q-RS10 (the owner's): should these calls also be drawn, when the function is the project's own?** Recommended: count first, decide
from step 3. If they are drawn, it is by kind (operators and index are the likely ones), and never for a function outside the project.

## 6. RS6-4: the code that sets up a static

```rust
static CONFIG: LazyLock<Config> = LazyLock::new(|| load_config());
fn run() { serve(&CONFIG) }
```

`load_config` runs the first time somebody reads `CONFIG`. Today it is drawn under `CONFIG` asked as an entry (row `const-body`), and
nowhere else: a path to a const or a static "is no site and no count" (RS4 §3). RS4 gives as its reason that an initializer runs at
compile time. That is true of a plain `const` or `static`, and not of the closure inside `LazyLock`, `OnceLock::get_or_init` or
`thread_local!`, which is an ordinary call at run time. The tree of `run` says nothing about it.

**The step.** Count `uncovered_static_init`, once for each place a body names a project const or static whose own body has at least one
call into project code. No edge: which reader runs it first is not known, and drawing it under every reader would say that each one
runs it. (`sem.sites` of the static is cached, so the question is cheap **[measure]**.) `thread_local!` is a macro that makes the
static: **[check]** whether a use of it reaches a def of ours at all, or is a `macro_generated` one.

| Do | Proof |
|---|---|
| the fixture first, then the note and its row in `policy.md` | `LazyLock` with a project call: 1 per place; a `const LIMIT: u8 = 3`: 0; a static that calls only `std`: 0; the tree unchanged |

## 7. RS6-5: a sweep that compares two builds

`typescript-analysis/tests/sweep.rs` asks for the graph of every def of a real project, writes one line per edge, and compares two
builds or two modes. Each TypeScript phase was accepted on "the samples do not move" or "these edges move, and here is why". Rust
has `sem/realproject.rs` (this repo's `core/`, counts only). The probe used for the sweeps of 2026-11-20 (`ENGINE.md`) went through
the public API and was never committed.

| Do | Proof |
|---|---|
| `tests/sweep.rs`, `#[ignore]`: the project, the file the session opens and the depth from the environment (`RS_SWEEP_*`, as `TS_SWEEP_*`); one request per entry-kind def under `catch_unwind`; the notes and reasons summed; a dump of the edges, sorted, by stable id; a comparison with an earlier dump | on `core/`: two runs of one build give equal dumps; a mutation of the resolver shows in the comparison. **[measure]** the peak footprint: the engine is the memory, so run it at `--test-threads=1` |

It holds for layer 1 as it is. RC1 adds the mode (`Precision`) and "never fewer edges" to it.

## 8. Later

| | What | Why it waits |
|---|---|---|
| **wrappers** | core's `Def.wrappers` says what a function is written inside; for Rust that would be its attributes, by path (`#[tokio::main]`, `#[get("/")]`, `#[test]`). `rust-syntax` leaves it empty, and an empty one is not written out. The body of a function under `#[tokio::main]` is read today with proc macros off (`ENGINE.md`, S-RS2), so no call is lost | nothing reads the field for Rust. Python's is empty too (D89). The rule for which attributes count (`#[inline]`, `#[derive]`, `#[cfg]` are not wrappers) is one rule for both, written first |
| **a function a library made** | `let f = dep::make(); f()`: TypeScript names it `External` after its maker (D56); Rust says `Unresolved(function_typed_value)` with `open_closure` or `open_fn_pointer` | nothing is lost or guessed today, only less said. It belongs with RC2, which answers calls through values; count it in RC0 |
| **what a library does with a function it is given** | TypeScript has stub rows for it (D82) | Rust's `[Passed]` edge already puts the function in the tree. Look again after RC2, with RC0's numbers |

## 9. What was compared and is the same

So that nobody compares these again: code outside the root (D33) · two defs with one marker, in the graph (D34) · a method with no
body is `Unresolved` (D43, D44) · passed edges (D22) · following the disk with `refresh` and `reload` · the cancel, before and inside a
request · the budget and its frontier · the two "cuts" lines of the CLI (H18) · a type as an entry · the wire and its merge · a policy
table that is a test · outlines and marker plans of a cut file never panic.

**Not wanted in Rust:** the compile-fail proofs of handles, one checker handle at a time, the typed views over downcasts (all three
guard tsrs's arena pointers); former names (no Rust name has moved); the class-body and decorator rows (Rust has neither).

Layer 1 ends here. Next: [`../05-context-layer/01-design.md`](../05-context-layer/01-design.md)
