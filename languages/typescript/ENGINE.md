# Engine: typescript

The TS0 spikes below were run on 2026-11-11 and their code deleted when TS0 closed; it is in git history at commit `147da9d`
(`languages/typescript/spikes/`).

- Upstream URL: https://github.com/oxc-project/tsrs.git
- Pinned commit / version: `13a31a4cac36b980db090a91ec12a3c3686de14d` (workspace version 0.24.0, follows TypeScript 7.1.0-beta)
- Engine crates used: `typescript-syntax`: `tsrs_parser`, `tsrs_ast`, `tsrs_core`, `tsrs_scanner`. `typescript-analysis`: those plus `tsrs_compiler`,
  `tsrs_tsoptions`, `tsrs_vfs`, `tsrs_checker`. **Not `tsrs_ls`** (see S-TS3: the resolver we wanted is private). Final list confirmed when TS1 and TS3 are built.
- Patches: none
- How to bump: an engine bump is a change of its own (only the pin, the lockfile, the `sem` module and this file).
  1. Change the `rev` once, in `[workspace.dependencies]` of `languages/typescript/Cargo.toml` (every `tsrs_*` line shares it).
  2. Build: cargo re-resolves the git source on its own when the `rev` changes, and every `tsrs_*` package comes from that one source. Commit the new `Cargo.lock`.
  3. `cargo test`, then `cargo test -p typescript-syntax` alone: the fast crate must still not compile the checker.
  4. Re-check every item this file and `engine/` name (the calls in the spike sections, later the "items we call" list) against the new source; fix `sem.rs` only.
     Then the two guards of H14 and H17: run the totality walk (`sem/view/tests.rs`) first, and regenerate the list of the engine's downcasts in
     `crates/typescript-analysis/clippy.toml` with the command written above it (183 at `13a31a4`, plus two of `ast.rs` named there); a downcast the
     new engine adds is unbanned until then.
  5. Write the new commit, its workspace version and the TypeScript version it follows (`[workspace.metadata.typescript]` in tsrs's `Cargo.toml`) here.
- Licence notice: tsrs is Apache-2.0, Copyright 2026 Max Schwenk and the tsrs contributors. It is a derivative work of TypeScript,
  Copyright (c) Microsoft Corporation, Apache-2.0, and the binary embeds TypeScript's `lib.*.d.ts` files. A binary that links
  `typescript-analysis` ships tsrs's `NOTICE` (which carries TypeScript's third-party notices) and `LICENSE` unchanged.

## Where the rest is

What each phase found in the engine, as built and measured, is in `engine/`, one file per phase, in the order the phases ran. A pointer
elsewhere that says "`ENGINE.md`, section X" means the section X of one of these files: the table lists every section. A `###` subsection (`S-TC1`, `N5`, …) is in the file of
the `##` section above it; `grep -rn '<its title>' languages/typescript/engine` finds any. A new phase writes a new file here and adds its row.

| File | Sections |
|---|---|
| [`engine/01-ts0-spikes.md`](engine/01-ts0-spikes.md) | Spike S-TS1: does it build as a dependency?; Spike S-TS2: can a long-running process parse without growing?; Spike S-TS4: can we find and edit the JSDoc of every kind of def?; Spike S-TS3: load a real project and resolve its calls |
| [`engine/02-ts3-loading-programs.md`](engine/02-ts3-loading-programs.md) | TS3: what `sem.rs` found when it loaded programs |
| [`engine/03-ts4-reading-bodies.md`](engine/03-ts4-reading-bodies.md) | TS4: reading a def's body |
| [`engine/04-ts5.md`](engine/04-ts5.md) | TS5 step 0: what the code already had, and two answers; TS5 step 3: a class is a construction; TS5 step 5: cancel at every check, and the steps that cannot be stopped; TS5 row 3c: a coverage test for rule 8; TS5 step H: the hardening batch (H1–H10, 2026-11-17); TS5 step 6 design: what the engine gives for following the disk (2026-11-17); TS5 step 6, commit 1 as built: the tracker and the stamps (`d3b394e`, reviewed 2026-11-19); TS5 step 6 as measured, and the sweep on four projects (reviewer, 2026-11-19) |
| [`engine/05-h14-to-h17.md`](engine/05-h14-to-h17.md) | H14, H15, H16 as built and measured (733e26c, ae59938; reviewed 2026-11-19); H17 as built and measured (477c4bd, 5362028; reviewed 2026-11-23) |
| [`engine/06-tc0-counts.md`](engine/06-tc0-counts.md) | TC0: what was counted |
| [`engine/07-tcl.md`](engine/07-tcl.md) | TCL as built and measured (`aa32042`, fix `fbee1b4`; reviewed 2026-11-24) |
| [`engine/08-tc1.md`](engine/08-tc1.md) | TC1 step 1 as built: the switch and the interned key (`c2452bb`; reviewed 2026-11-24); TC1 step 2 as built: a body as plain data, and the gate (`bac93f9`; reviewed 2026-11-24); TC1 step 3 as built: the hand-overs in the table (`6b7c2ef`; reviewed 2026-11-24); TC1 step 4a as built: values and their laws, the key's parameters (`7b680b7`; reviewed 2026-11-24); TC1 step 4b as built: the layer runs, and knows nothing (`9530a7d`; reviewed 2026-11-24); TC1 step 5 as built: the context harness and the tour (`07077d3`, `aa67599`; reviewed 2026-11-24); TC1 step 6: the sweep with the layer on; TC1 step 7: the engine items `sem/flow.rs` calls; TC1: done (2026-11-24) |
| [`engine/09-tc2.md`](engine/09-tc2.md) | TC2 step 1 as built: the digest in core, the scenario level per scenario (`d36d7b9`; reviewed 2026-11-24); TC2 step 2 as built: `Expr::Param` and the parameter table (`4bb4e98`; reviewed 2026-11-24); TC2 step 3 as built: values, `eval` answers (`36434b3`; reviewed 2026-11-24) |
| [`engine/10-tc3.md`](engine/10-tc3.md) | TC3: before the design, V-NOC's open sites by where the called function comes from (reviewer, 2026-11-25) |
| [`engine/11-tc4.md`](engine/11-tc4.md) | Before TC4, step 0a as built: the cap on contexts per function (`c6b88b2`, `7021f7a`; reviewed 2026-11-26), and `createProgram` at the cap; step 0b as built: the allowance by site (`d581079`; reviewed 2026-11-26); TC4 step 1 as built: the table reads objects (`9e64de5`; reviewed 2026-11-26); step 2: values for objects, off (`e698cfe`) |
| [`engine/12-tc5.md`](engine/12-tc5.md) | TC5 step 1 as built: the rows blessed, `instances-off.txt`, and the facts read by nothing (`Expr::New`, `Expr::This`, the static class, the receiver, `Sem::member_of_class`, `Sem::bases`) (`8acc2bc`, `4125e71`; reviewed 2026-11-29); the compiler: the same graph, +6.5% graph time with the layer on; step 2 as built (`fb45e0d`, `b42fd7f`): instances get a value, the samples, vscode's `TextModel` (row 12 measured); step 3 as built (`c3f5156`, `d2cb7d7`): the replacement, the allowance, `two-callers` precise; step 4a as built (`408127a`, `ba331f9`): a method's `this`; step 4b as built (`23c8c7f`, `254012a`): constructions, captures, the property's write; step 4c's first part as built (`c53dd36`, `6c3237a`): a class field's function follows the constructor's writes, and the holes the review found, closed by `d4943b3`, `4b2413b`; 4c-3 (`d345ccc`, `357e8f0`): an engine-named initializer that cannot run is not drawn; TC5 step 6c as built (the review before the tag); TC5 step 7: the engine items the layer's own files call |
| [`engine/13-cost.md`](engine/13-cost.md) | C1 as built: the tables counter, `around` from the outline, three per-request memos, rustc-hash; the samples timed against `cli-tc5-8` (reviewer, 2026-12-03); C1's profile; C-close as built (`59571ca`, `c16ffff`; reviewer 2026-12-04) |
| [`engine/14-wrapped.md`](engine/14-wrapped.md) | W0 spike A: the wrapper's declaration (`64f04c3`; reviewed 2026-12-04); W0 spike B: implementations of a member (`64f04c3`; reviewed 2026-12-04); W1 commit 1 as built: the readers (`1962024`; reviewed 2026-12-04); W1 commit 4a as built: the outline (`747ed22`; reviewed 2026-12-04); W1 commit 4b as built: the rows (`1415f74`; reviewed 2026-12-05); What the spikes decide |
| [`engine/15-stubs.md`](engine/15-stubs.md) | S0 of the stubs plan (six sittings `42a4744`–`d76514c`; reviewed 2026-12-05/06): spike 2 a row finds its function (the gate; three call routes, by the name kept), the census, keys and where a key read ends, the ground beside the analyzer's own sites, spike 3 the words tried on real sites |
| [`engine/16-tc6.md`](engine/16-tc6.md) | TC6 step 9: what return values cost and bought on the four projects, before and after (reviewer, 2026-12-22) |
