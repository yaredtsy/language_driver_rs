# Wrapped functions: what the engine says

Part of `languages/typescript/ENGINE.md`. The plan is `docs/03-typescript/13-wrapped-functions/`; a section per step.

## W0 spike A: the wrapper's declaration (`64f04c3`; reviewed 2026-12-04)

**Question** (`07` §3). At a call `wrap(f)` or `wrap(opts)(f)` with `f` written in place, can tsrs give the declared type of the
parameter `f` is passed to and the declared return type of the same signature, before the call's types replace the type parameters,
and can the two be compared into the three classes of `05` §3?

**Answer: yes, with public items only, at the pin `13a31a4`.** The resolved signature of the call is instantiated, but its
`declaration()` is the declaration node, and `get_signature_from_declaration_exported(decl)` reads that node's own signature, whose types
still name the declaration's type parameters (`T` / `T`, `(...a: A) => void`). The overload the call chose is the one whose declaration
comes back: `over(() => {})`, `over((a: string) => {})` and `over(f, true)` gave the first, second and third overload.

**Engine items** (all public): `Checker::get_resolved_signature_exported(call)`, `Signature::declaration()`,
`Checker::get_signature_from_declaration_exported(decl)`, `Signature::parameters()` and `type_parameters()`,
`Checker::get_type_of_symbol_exported`, `Checker::get_return_type_of_signature_exported`,
`Checker::get_signatures_of_type_exported(t, SignatureKind::Call)`, `Checker::type_to_string_exported`, `Type::flags()` against
`TypeFlags::TypeParameter`.

**The rule the spike applied** (`07` §3): class 1 when the first parameter's type is a type parameter and is the return type; class 2
when both have exactly one call signature and their parameter lists are the same types, one for one, with at least one parameter (a rest
parameter of a type parameter compares as that parameter); class 3 otherwise. `parameters()` leaves out a `this` parameter, so Effect's
body type (`this: unassigned`) still compares.

| Call | Class | Declaration the call resolved to |
|---|---|---|
| `memo(f)`, `useCallback(f, [])`, `over(f, true)` with `<T>(f: T, flag): T` | 1 | `FunctionDeclaration` |
| `debounce(f)`, `typed(f)`, `wrapWith(opts)(f)` | 2 | `FunctionDeclaration`; `FunctionType` for `wrapWith(opts)(f)` |
| `Effect.fn("x")(f)`, fixture and `effect` 4.2.0 (`Effect.d.ts:19189`) | 2 | `CallSignature` |
| `Effect.gen(f)` | 3: its return type is not callable (a program, not a function) | `MethodSignature` in the fixture, `CallSignature` at `Effect.d.ts:2126` |
| `watch(f)`, `watchEffect(f)` | 3: both parameter lists are empty | `FunctionDeclaration` |
| `create(f)`, `forwardRef(f)` (declared in the fixture) | 3: the lists differ, 2 against 0 and 2 against 1 | `FunctionDeclaration` |
| `lazy(() => import(…))`, `chain(f).pipe(…)`, `plain(f: Function): Function` | 3 | `FunctionDeclaration` |

**V-NOC's frontend, with the real `@types/react`** (reviewer, the spike's release build, a `tsconfig.json` that extends
`tsconfig.app.json`): 2,396 files loaded and bound in 161 ms; 532 calls with a function written in place as the first argument of a call
on a `const`'s spine (the spike applies none of W1's filters, so store hooks and `.find` / `.map` are among them). Mean 0.14 ms a call, the
first 3.0 ms, the slowest 14.3 ms; 6 calls have no declaration on their resolved signature.

| Class | Calls | Wrappers |
|---|---|---|
| 1 | 95 | `useCallback` 79, `React.useCallback` 8, `useEffectEvent` 8 (`<T extends Function>(callback: T, deps): T`, `index.d.ts:1804`) |
| 2 | 0 | |
| 3 | 437 | `useMemo` 71 and `React.useMemo` 6 (`() => T` against `T`, `index.d.ts:1812`), `memo` 14, `forwardRef` / `React.forwardRef` 7, `lazy` 2, `create` 3, the store hooks (`useProjectStore` 109, `useVersioningStore` 87, …), `setTimeout`, `.find` / `.map` / `.filter` |

So on a React app, W2 would link exactly the `useCallback`-style handlers (class 1, the engine's own answer), and `useMemo` (D77's named
computation) is class 3: a call of its name is never linked to the def, which is right, since the name holds data. React's `memo` and
`forwardRef` are class 3 too: their components stay `function_typed_value` at `<X />`.

**What a call of the holder reaches in the checker.** For class 1 the call's signature declaration is **the function written in place**
(an `ArrowFunction`, or a `FunctionExpression` for `memo(function MemoNamed() {})`): the checker instantiates `T` as that function's
type, and the type keeps its declaration. So the probe of 2026-12-03 (`Memo()` reaching the def `Memo`) is the identity type, not the
named function expression. For class 2 it is the wrapper's own `FunctionType` or `CallSignature`, never the wrapped function; for
`plain` there is none.

**What the analyzer does with that today** (reviewer, `corpus/bin/cli-c1`, layer on): `const onSave = useCallback(() => { run(); }, [])`,
`const memoed = memo((n) => …)`, `const later = debounce((s) => …)` inside a function, then `onSave()`, `memoed(1)`, `later("x")`: all
three are `Unresolved`, `function_typed_value`, "a call's result". The callee path does not take the class-1 answer, because
`declarations_of_signature` (`sem/hierarchy.rs`) keeps a declaration only when it is a valid call-hierarchy declaration or a D21 property
arrow, and an arrow written inside a call is neither. So W1b changes nothing at a call of a wrapped name, as `09` §2.3 wants, and W2 can
take class 1 from the signature's declaration with no new engine item.

**The spine.** The spike walked through a property access (`.length`, `.pipe`) without asking whether it is called, so it collected
`const second = Effect.fn("z")(function* () {}).length`. W1's rule does not: the holder's value must be a call (`08` §2, "call"), and
`….length` is a property access. `08` §5 gains that fixture.

**Time.** Fixture: 21 calls, the first 1.45 ms, mean 0.25 ms. Effect probe: 6 calls, the first 1.3 ms, mean 0.47 ms. Load and bind: 13 ms
for 96 files, 46 ms for 221.

**Not covered.** More than one call signature on either side gives class 3 in the spike's check; a union-typed parameter, or a type
parameter constrained to a function type, would need more. Neither appeared in the fixture or the probe.

## W0 spike B: implementations of a member (`64f04c3`; reviewed 2026-12-04)

**Question** (`07` §4). At a member call through a project interface (`w.write()`, `analytics.record("x")`), does `tsrs_ls`'s
`provide_implementations` (`findallreferences.rs`) list the implementations, including properties of object literals?

**Answer: yes, in every case of the table.** The spike builds a language service as `tsrs_ls`'s integration test does (a `Host`,
`lsconv::new_converters`, `new_language_service`) and asks at the property name of each member call whose target is a signature without
a body. A reference entry's node is `pub(crate)`, so the kind below is the spike's own lookup at the returned position. The service needs
its own checker, so the one that found the calls is released first.

| Case (`07` §4) | Found | Listed as |
|---|---|---|
| 1. a class that `implements` the interface | yes | the `MethodDeclaration`'s name |
| 2. `const w: W = { write: () => {} }` | yes | the `PropertyAssignment`'s name |
| 3. `use({ write() {} })` with `use(w: W)` | yes | the literal's `MethodDeclaration` name |
| 4. `S.of({ record })`, `record` a wrapped function | yes | the **variable** `record` (`store.ts:40` on the Effect probe), not the shorthand property |
| 5. `function make(): W { return { write() {} } }` | yes | the literal's `MethodDeclaration` name |
| extra: an interface with no implementation | no | nothing to find |
| extra: a class and a literal | yes | both; the literal first, then the class |

Case 4 is what W3 needs: the listed name is the holder's name, which is the `name_range` of the def W1 makes, so the def is found by
`def_of` with no new reading. The contextual type of every literal with such a property also names the interface (W2, W3, W5, W7 of
the fixture), a second route that nothing needs so far. A bodiless method of a library type (`S4.of(…)`) is queried too and lists only
its own signature.

**Time.** Effect probe: the first question 24 ms (cold checker), later ones 0.1 ms. Fixture: the first 5 to 7 ms, later 0.1 to 0.3 ms.
**Stable:** the same list in the same order on a second question in one process, and the same output across three runs.

**V-NOC's frontend** (reviewer, the spike's release build, the same `tsconfig.json` as spike A): 83 member calls on a signature without
a body. **68 have implementations listed**, nearly all properties or methods of object literals (store actions written in `create(…)`'s
literal, props objects); **15 have none**: 7 store actions called through `useXStore.getState().f()` (`useReplayStore`, `useMirrorStore`,
`useSidebarModalStore`), 4 members of a ref filled by an imperative handle (`playgroundRef.current?.run`), 3 members of a hook's result
(`versionDiff.clearDiff`), 1 node-data prop (`data.onCodeToggle`). For those the spike's second route found a literal with a property of
that name, and why the engine does not list it was not looked into: W3's design starts there. The same list in the same order on a
second question, for all 83. The first question 41 ms (cold), later ones about 0.5 ms; the whole run 1.1 s, peak RSS 163 MB.

## W1 commit 1 as built: the readers (`1962024`; reviewed 2026-12-04)

**What it is.** `typescript-syntax/src/sem.rs` only. `NodeKind` gains `CallExpression`, `PropertyAccessExpression`, `NewExpression`,
`TaggedTemplateExpression`, `AwaitExpression`, `YieldExpression`, `JsxElement`, `JsxSelfClosingElement`, `ImportDeclaration`,
`ImportEqualsDeclaration`; each was `Other`, and the coder checked that every match in the crate sends it to the same arm as before
(`outline.rs` `visit`'s guard `Other && !statements.is_empty()` fails at its first half now, and no new kind has statements).
`arguments(call)` (a call's or a `new`'s; empty for any other kind, because tsrs's `Node::arguments()` panics on them) and
`top_level_names()` (sorted, no duplicates: import default, namespace and local specifier names, `import e = …`, top-level function,
class, enum and identifier-named namespace declarations, every name of a top-level variable through object and array patterns).
`expression()` already gives a call's callee and a property access's object, and `name()` its member: no new reader for those. Both
new readers carry `cfg_attr(not(test), expect(dead_code, …))` until commit 4 calls them.

**Engine items:** `Node::arguments`, `Node::kind`, `Node::import_clause`, `Node::as_import_clause` → `ImportClause::named_bindings`,
`Node::name`, `Node::elements`; the existing `Node::expression`.

**Reviewer:** `typescript-syntax` 97 passed (the lib target 18 → 24: five tests of the prompt and the coder's
`new_without_a_list_has_no_arguments`); clippy clean with and without `--all-targets`; the coder's whole workspace 614 passed, 13 ignored;
`cargo tree` shows no `tsrs_checker` under the fast crate. One expectation of the prompt was wrong (it left out `outer`, a top-level
function); the coder stopped rather than change it, as asked.

**Noted:** a node is not unique by its text (the statement `f(a);` and the call `f(a)` can cover the same bytes), so a test that finds
a node by its text must accept every kind at that text. The rule of commit 4 works on the nodes the walker holds, never on text; the
analysis finds a def's node by span **and** a kind that can be a def (`FileDefs`).

## W1 commit 4a as built: the outline (`747ed22`; reviewed 2026-12-04)

**What it is.** `typescript-syntax/src/outline.rs`: `Walker::wrapped(init) -> Option<Wrapped>` is the one copy of the wrapping shape
(08 §2: a call; the spine through calls of calls and methods on calls; the last callee a name or a property chain on one, bound at the
top of the file, collected once per file by `top_level_names` and binary-searched; exactly one anonymous arrow or function expression
among the spine's direct arguments, and it is the first of its call). It answers the function, the wrapper text and filter (c)
(`does_something`: a call, `new`, JSX element, tagged template, `await` or `yield` anywhere under the body, nested functions included).
The three holders (`const` with an identifier name, class property, property of a scoped literal) call `wrapped_holder`: it pushes the
def when (c) holds or the holder's JSDoc has a marker (`has_marker`, the same reading `outline_with_nodes` does afterwards: D78), then
opens a `.<locals>.` frame named by the holder whether or not there is a def (D79), via the new `enter_new(qualname, index)`. D80:
`property_arrow` opens a frame the same way. `walk`, `has_def` and `starts_def` take the text and the `MarkerStyle`.
- **Former names**: every `Frame` carries `former: Option<Former>` (the name, `is_function` and def index the rule before W1 sees at that
  point), and a literal's scope is `Scope { name, former }`. A frame that rule did not have (a wrapping shape, a D21 arrow) copies the
  former of the frame under it, so what is inside is named as if it were not there. Exposed as `former_names(text, dialect, style) ->
  Vec<FormerName>` (`#[non_exhaustive]`, one per def with no wrapper, in `defs` order); a proof tool, V-NOC does not migrate.
- **CLI**: `outline <file>` ends a wrapped def's line with `  wrappers: <text>`; `--former` prints the old rule's outline in the same
  format; `--renames` prints `<former> -> <qualname>`.
- **Wrapper text** is rebuilt from the nodes, so a method called on a call's result reads as a member of that call's callee:
  `schema.object({}).refine(fn)` → `schema.object.refine`, `z.object({…}).superRefine(fn)` → `z.object.superRefine`.
- **Tests**: `tests/wrapped.rs` pins the three fixtures' outlines with `wrappers` and markers (the testkit's `format_outline`, in core,
  does not print `wrappers`: printing it waits for commit 5, which builds Python anyway; commit 5 is out of v0.5.0 by D89). `former_names_give_the_old_outline` compares
  `former_names` with `tests/snapshots/former/`, the old code's outline of the 51 fixtures that existed at W1, a frozen set.

**Engine items:** none new. The rule reads `kind`, `arguments`, `expression`, `name`, `body`, `children`, `span`, `slice`, `params`,
`above` and `top_level_names`, all through `sem.rs`.

**Reviewer:** the three fixtures' outlines match a list I wrote by hand before the coder's report, line for line (5 renames: `inner`,
`arrow`, two `fmt`, `api.h`). Old snapshots moved: only `object_literal_arrows.ts` (four defs in `withInner.load`, D80). TypeScript
workspace 619 passed, 0 failed, 13 ignored (`--no-fail-fast`, my run); clippy `-D warnings` clean on the syntax, CLI and analysis crates;
`cargo fmt --check` clean.

**Proof 3** (old `cli-c-close outline` == new `cli-w1-4a outline --former`, byte for byte): 0 differing files of T3 server 1,677,
web 2,305, packages 1,498, vscode `src` 11,884, compiler `src` 600 (coder) and V-NOC frontend 395 (mine).

| | new defs | plan (07 §2.1) | renames | plan (function defs only) | occurrence moved |
|---|---|---|---|---|---|
| T3 server | 3,142 | 3,142 | 1,803 | 1,621 | 131 |
| T3 web | 616 | 620 | 39 | 24 + 2 | 3 |
| T3 packages | 1,643 | – | 1,144 | 860 + 6 | 25 |
| V-NOC | 176 | 176 | 23 | 16 | 0 |
| vscode | 495 | 494 | 27 | 25 + 10 | 7 |
| compiler | 61 | – | 27 | – | 1 |

New defs and renames leave test files out, as the plan's scripts did (counted in: server 4,053 / 2,020, web 856 / 64, packages
2,038 / 1,222, vscode 975 / 65). Occurrence moved counts every file. V-NOC's 23 renames are all D79: 18 Function, 3 Method, 2 Type; some end
an old collision (two defs were both `SelectNodeDialog.<locals>.IconComp`; handlers written inside `TreeLeaf`'s `forwardRef` were
top-level `onDragStart`, `onDrop`…). vscode is below the plan because the script that counted 25 applied neither (b) nor (d): its
example sites are `moves.map((move) => …)` (a local) and `derived(this, reader => …)` (the function is second), which the rule does not
name by design; the one example both name (`playwrightTab.ts`) is renamed. Occurrence moves (08 §2 "one consequence"): a new def takes
a name a later def has, e.g. `export const X = Y.mapFields((fields) => …)` before `export type X = typeof X.Type` (the type 0 → 1), or
a local `const getCommonSourceDirectory = memoize(() => …)` in `createProgram`; most of T3 server's 131 are in test files.

V-NOC's wrapper texts: `useCallback` 79, `useMemo` 56, `useEffectEvent` 8, `React.useCallback` 7, `React.useMemo` 5,
`React.forwardRef` 5, `useWalkthroughStore` 4, `create` 3, `lazy` 2, `forwardRef` 2, and one each of `z.object.superRefine`,
`useProjectStore`, `useMirrorStore`, `editor.onDidLayoutChange`, `createExtension`.

**Time:** `outline` over vscode `src` (11,884 files, one process per file, median of three): `cli-c-close` 35.15 s, `cli-w1-4a` 36.26 s
(+3 %; process start dominates).

**Analysis tests that moved** (both binaries run on each row): the file entries of `file-entry/src/{store,button,schema}.ts` draw
`useStore` / `Button` / `S [Passed]` first (the passed edge sits at the holder's name) with their calls under them; the construction
counter `construct_initializer_sites` of `constructsWithTwoFields` 3 → 2 (`WithTwoFields.y` is a wrapped Method def, `inner()` is its
own, pinned by `WithTwoFields.y | inner | call inner`). `WithWrappedArrow.x` became a wrapped def too, so the fixture now holds
`[0].map(() => inner())` (no shape), keeping a row for "an anonymous function that is part of a field's initializer stays with the class
body" (2). No analysis snapshot moved. A wrapped class field is not reached from a construction (as an arrow field is not): 4b's row
`wrapped-class-property` and its proof 2 face that.

## W1 commit 4b as built: the rows (`1415f74`; reviewed 2026-12-05)

**What it is.** Tests only (`git diff -- src` empty). The fixture project `tests/fixtures/wrapped` (fake package
`node_modules/wrapkit`: `wrap`, `fn`, `register`, `forwardRef`, `Analytics`; `src/types.d.ts` declares the JSX namespace) and two context
projects, `fixtures/context/wrapped-capture` and `wrapped-project-wrapper`, byte for byte the reviewer's drafts. The six policy rows
`wrapped`, `wrapped-nested`, `wrapped-by-name`, `wrapped-call`, `wrapped-jsx`, `wrapped-class-property` and the two context rows were
written into `policy.md` with hand-written trees before the run (`98a325a`); every snapshot agreed with its row. A file-entry test
(`src/call.ts` → `record [Passed]` ▸ `send`). `tests/wrapped.rs`: proof 2 and the `library_made_function` count of `wrapped-call` and
`wrapped-jsx` (1 each), which the row snapshots do not print.

**Proof 2** (`every_wrapped_def_is_led_to_by_the_body_it_is_written_in`): for every wrapped def of every project one level under
`tests/fixtures` and `tests/fixtures/context` (a nested project such as `outside-root/app` is not searched; none has a wrapped def), the
graph of its parent def (or of the file) has a passed edge to it, the def matched by file, qualname and occurrence (D20). **12** led to
(`file-entry` 3, `wrapped` 7, context 2), **2** in a class body listed apart (`WithTwoFields.y`, `Panel.handle`: D81); both numbers are
asserted.

**Commit 3's guards probed** (each removed alone, the crate's tests run, reverted): removing `|| wrapped` in `Sem::handed_over` (no
hand-over where it is written) fails rows `wrapped`, `wrapped-nested`, `wrapped-by-name`, `wrapped-jsx`, both context rows, six
`file_entry.rs` tests and proof 2 (at `Button`: the def is not in the graph); removing the `wrapped_def_of_declaration` block (no
hand-over by the name) fails `wrapped-by-name` and both context rows. `wrapped-call` and `wrapped-class-property` pass under both, as they
should: neither depends on a hand-over.

**Coverage** (`measure_coverage`, `TS_MEASURE_ROOT` = `tests/fixtures/wrapped`; the test also needs `TS_MEASURE_FILE`, any file of the
project, here `src/store.ts`): 7 files, 29 call-like nodes, missed 0 (27 drawn, 1 excluded by policy: an intrinsic JSX tag, 1 counted:
the field initializer), and 11 passed edges the scan does not count.

**Also moved:** the six bit-off snapshots of `src/calls/keyed.rs` (`locals-off.txt` … `instances-off.txt`) gained the two context rows'
sections, 10 lines each, 0 deleted, as every context row since TC5 4a did (now said in `policy.md`'s context section).

**Reviewer:** TypeScript workspace 622 passed, 0 failed, 13 ignored (`--no-fail-fast`, my run; 619 + the file-entry test + the two of
`tests/wrapped.rs`).

## W1 proofs 3, 4, 5 and the measure (`6b6e5ce`; reviewed 2026-12-05)

Every run compares the code W1 branched from (`ff3f47a`, the code of C-close) with W1 (`0920271`), release builds. The coder built the
test binaries of both from the same `tests/sweep.rs` (the old code compiles with it unchanged); the reviewer ran V-NOC with them.

**The dump** (`6b6e5ce`, `tests/sweep.rs` only). `TS_SWEEP_EDGES=<file>` writes one line per edge of every graph of the run, sorted,
duplicates kept: `<file of the from def> <absolute start> <absolute end> <passed 0|1> <to>`, the target named by file and `range.start`
(not by qualname: D79 renames keep the range). A line does not say which def owns the site, so two builds compare whatever owns it; a
site drawn twice shows as a duplicate. Split the passed lines with `awk -F'\t' '$4 == 0'`, not `grep -v $'\t1\t'` (an offset of 1
matches the grep). One unit test on the line format. `TS_SWEEP_SITES` could not do this: it writes open sites only, keyed by the owning
def with offsets relative to it.

**Proof 3, no call lost** (`measure_coverage`):

| Project | Files | Call-like nodes scanned, before / after | Missed | Passed spans the scan does not have |
|---|---|---|---|---|
| effect-probe | 2 | 28 / 28 | 0 / 0 | 0 → 9 |
| TypeScript 5.9.3 compiler | 77 | 50,750 / 50,750 | 0 / 0 | 5,719 → 5,771 |
| V-NOC frontend | 396 | 7,656 / 7,656 | 0 / 0 | 228 → 587 |

Excluded, counted, accessor spans, start-only anchors, shared anchors and cuts are the same before and after on all three.

**Proof 4, only the owner moved** (the sweep, layer off, depth 1, `TS_SWEEP_FILE_CODE=1`):

| | effect-probe | compiler | V-NOC frontend |
|---|---|---|---|
| call lines (not passed), before / after | 28 / 28 | 50,764 / 50,764 | 6,570 / 6,570 |
| diff of the call lines | empty | empty | empty |
| passed lines: added / removed | 9 / 0 | 52 / 0 | 359 / 0 |
| defs (graphs made) | 6 → 12 | 12,136 → 12,174 | 1,871 → 2,047 |
| distinct defs the added passed lines reach | 6 | 38 | 176 |
| contexts | 7 → 20 | 46,694 → 46,785 | 3,672 → 4,041 |

Every new def is reached by a new passed line (distinct targets = new defs, counted from the dumps); 38 of the compiler's 52 sit at the
def's own place (09 §2.1: handed over where it is written), the rest are mentions of the name (`emitter.ts`
`getCommonSourceDirectory`). On V-NOC most new defs are reached twice (113 of 176), up to 8 times: the place and the mentions, mostly
hook dependency arrays (row `passed`). `decl_not_in_outline` and `engine_kind_unhandled` are 0 in every run; every unresolved count and
`language` counter is identical before and after with the layer off.

**With the layer on** (not part of the proof; V-NOC, depth 1): one site differs, `unresolved` 509 → 508. In `useTreeNodeState`,
`childFilter(child)` inside `useMemo(() => …)`, where `childFilter` is the hook's parameter with a default `() => true`: before, the
site was the hook's and drew both values (D72: the default joined with the declared type: `anonymous_function_called` and
`function_typed_value`); after, it is the wrapped def's, which at depth 1 is a root, and a root's captured parameter is its declared
type only (`function_typed_value`). **Not a W1 rule**: probed with `cli-c-close` and `cli-w1-4a`, a nested `function` inside the same
kind of outer function gets the same single edge as a root, before W1 as after; from the outer function both builds draw the same two
plus two unresolved. Whether a root's captured defaulted parameter should get the default too (D60) is a question of its own, not
asked here.

**Proof 5, the trees** (reviewer, `cli-c-close` and `cli-w1-4a`, layer on, the V-NOC samples and others):
- TaskDetailPanel 303 → 344 lines: `SelectNodeDialog`'s `useCallback` / `useMemo` bodies are `[Passed]` defs with their calls under
  them; call / construct / external / unresolved unchanged (145 / 2 / 292 / 28); passed 18 → 32 (dependency-array mentions); contexts
  91 → 97. Names drawn differently are D79 renames (`IconComp`, two defs now distinct; `flattenAll`).
- Dashboard 2,720 → 3,506 lines; passed 97 → 362; contexts 569 → 697; call +6, external +9, unresolved +3. Separated with the dump
  (sample entry `Dashboard`, whole, layer on): **0** (site, target) pairs lost, **53** new, all in `Docs/Version.ts`:
  `export const VersionDiffExtension = createExtension(({ editor }) => { … })` is a wrapped def now and `DocumentEditor.tsx` hands it
  over by name (`useExtension(VersionDiffExtension, …)`, row `wrapped-by-name`), so the tree walks a body that was the file's own code
  before (12 def, 35 external, 6 `any_or_untyped`: proof 5's `any_or_untyped` 7 → 13). 88 sites are drawn in fewer contexts (2 → 1): a
  wrapped def has its own contexts instead of the enclosing def's.
- HomePage: `formSchema` (`z.object(…).superRefine(…)` at the top of the file, handed to the form resolver by name) `[Passed]`, +6
  external, +1 context.
- vscode `TextModel`: `Emitter._removeListener` moved under `Emitter.event.<locals>.result [Passed]` (`toDisposable`), drawn three
  times (where it is written and two mentions).
- The private codebase: both trees cut by the render cap (graph complete), not comparable as trees; the graph: call 25,747 → 25,975,
  external +127, unresolved −17, passed 1,432 → 2,317, contexts 6,455 → 6,754.

**The measure** (09 §5; V-NOC frontend; one machine, noise in milliseconds).

`--timing`, the three sample entries, one run each (open and graph times are noise at this size; tables and contexts are the measure):

| Entry | Depth | tables, before → after | contexts | passed | frontier (cut) |
|---|---|---|---|---|---|
| Dashboard | whole | 589 → 715 (+21%) | 569 → 697 | 97 → 362 | none |
| Dashboard | 3 | 298 → 354 | 272 → 297 | 53 → 155 | 146 → 169 |
| HomePage | whole | 68 → 69 | 66 → 67 | 8 → 9 | none |
| HomePage | 3 | 50 → 50 | 49 → 50 | 5 → 6 | 25 → 26 |
| TaskDetailPanel | whole | 101 → 107 | 91 → 97 | 18 → 32 | none |
| TaskDetailPanel | 3 | 91 → 94 | 83 → 87 | 18 → 32 | 9 → 14 |

At a fixed `--depth` the tree reaches less: a wrapped def's calls are one level further down (Dashboard at depth 3: call 467 → 442,
unresolved 96 → 63). Same budget, a deeper tree; not a loss of calls.

The sweep's cost loop (every def and file, depth 1, three rounds interleaved, median; peak memory footprint):

| | layer off | layer on |
|---|---|---|
| before | 0.59 s, 153.1 MB | 0.75 s, 159.6 MB |
| after | 0.56 s, 150.8 MB | 0.54 s, 160.2 MB |

No cost visible at depth 1: the walks are the same code split into more defs (1,869 → 2,045), and the wall times are within the rounds'
spread (0.39–1.01 s). The cost is per request, in tables and contexts, where a tree now walks bodies it did not reach (Dashboard +21%).
There is no line to pass (D62).

**Not run:** T3 Code with its dependencies (about 3 GB; the disk had 6 GB free and other sessions use it). The tag notes say so.

**Reviewer:** the dump's commit read (one copy, a test feature, absolute offsets, target by range); every number of proofs 3 and 4
recounted from the coder's dumps; V-NOC run by me.

## W1c step 1 as built: members written in place (`fbe0a07`; reviewed 2026-12-07)

**What it is** (D87). In `typescript-syntax/src/outline.rs`, one function, `Walker::member_of`, says which property of an object literal
holds a def: `Member::Arrow` (a `const` literal's function, D21), `Member::Wrapped` (D76's shape, in any literal), `Member::GivenBack`
(an arrow or anonymous function of a literal a function gives back). "Given back" is a `bool` parameter of `object_literal`, set only by
`visit_given_back` (reached from the new `ReturnStatement` arm of `visit`, from `arrow` for an anonymous arrow's body, and from
`function_body` for an arrow def's body) and by a property value of a given-back literal, including a wrapped nested literal
(`{ … } as const` under a given-back literal, read as D21 (1)(b)). `NodeKind::ReturnStatement` is new in `sem.rs`; `expression` is
asked only after the kind says so. The new frames go through `enter_new` and the new defs through `add(…, None)`. No analysis source.

**Fixtures.** `members_in_place.{ts,js}` with their `former/` copies (the frozen set is now 53 files); the expected outlines were written
before the run and matched. The four policy rows and the context row `member-call`, hand-written at step 0, came out as written. Moved,
each with a reason: the six bit-off snapshots of `src/calls/keyed.rs` (+2 lines, 0 deleted each); `file_entry.rs`'s store tests (`inc`
is now `useStore.<locals>.inc [Passed]` with `log` under it: §8 row 2); `tests/wrapped.rs` `LED_TO` 12 → 13 (`make.<locals>.run`).
`typescript-syntax/tests/wrapped.rs` `old_outline` now asks only that the former entries are in order and unwrapped: a D87 (2) def has
no wrapper and no former name. The frozen `former/` files and proof 2 on real code still pin the former rule byte for byte.

**Proof 2, the coder's** (`cli-c-close outline` = `cli-w1c-1 outline --former`): 0 files differ of 1,677 (T3 server), 1,498
(packages), 2,305 (web), 11,884 (vscode), 600 (the compiler). No def lost on any.

**Recounted by the reviewer.** The coder's "new defs" (680 · 668 · 476 · 1,277 · 233, by its own non-test filter) is not the script's
file list, so it does not compare with §3. Joined to the script's own rows instead (`qst5.cjs --tsv` on `t3code-effect/apps/server`,
each row looked up in `cli-w1c-1 outline` by key and line): of the 523 wrapped members that do something, **523** are defs; of the 210
returned arrows that do something, **208** (the 2 others are in a class's `extends Context.Reference<…>("…", { defaultValue: () => ({ … }) })`,
a heritage clause the outline has never searched); of the 32 that do nothing, **0**; of the 1,343 arrows in an argument, array, branch
or other place, **0**. So the rule is the script's on that tree, 731 of 733.

**V-NOC** (`src/frontend/src`, 395 files, reviewer): proof 2 0 files differ; against `cli-w1-4a`, **97** new defs (§3 said 97), 0 lines
gone: no existing def renamed and no `occurrence` moved (the stop of §12 does not apply).

**Moved occurrences** (coder's, against `cli-w1-4a`): 9 server, 4 packages, 0 web, 53 vscode, 13 compiler. Each has a new def of the
same qualname written before it (`twin` in the fixture), or on vscode 5 follow a def of that qualname renamed away. These are the
renames rule 10 allows this release (D79, D87); the tag notes list them.

**Not covered yet** (step 3): proof 3's test (`every_wrapped_def_is_led_to…`) visits only defs with `wrappers`; the D87 (2) defs are led
to in the policy rows, not on real code.

**Reviewer:** TypeScript workspace 623 passed, 0 failed, 13 ignored (my run on `fbe0a07`).

## W1c step 2 as built: a wrapper inside a wrapper (`18b4998`; reviewed 2026-12-07)

**What it is** (D88). `Walker::wrapped` reads twice: `read(init, false)`, D76's direct reading unchanged, and only when it gives nothing
`read(init, true)`, where an argument of the spine also carries the function when it is a call that `read` itself answers for (once per
argument, so linear in the expression). Exactly one carrier, argument 0, every level's last callee bound at the top of the file.
`Wrapped::wrappers` is a list, outermost first, and `Def::wrappers` is set from it. Holders, frames and former names unchanged; no analysis
source.

**Fixtures.** `nested_wrappers.{ts,js}` with `former/` copies blessed against `fbe0a07` (frozen set 55); the hand-written outline is pinned
with its wrappers in `typescript-syntax/tests/wrapped.rs` (the snapshot format does not print them). Every case as written, including
`wrap(fn, other(g))` → `wrappers: wrap` (the direct reading wins, `qualnames.md`). The row `member-store` passed as written in both halves;
on `fbe0a07` it failed at the entry (no def `useCount`: nothing wrapped, and the action under a wrapped arrow was not a def either).
Moved: the six bit-off snapshots (+4 lines each, 0 deleted); `LED_TO` 13 → 14 (`useCount`).

**One W1 expectation changed, decided by D88.** `const s = a.pipe(ns.map((x) => run(x)))` was "none" at W1 (08 §5) because the function is
an argument of an argument; it is now Function `s`, `wrappers: a.pipe, ns.map`. That is the nested reading as D88 was counted: the
script's 108 on T3's server include such chains (`TrimmedNonEmptyString.pipe > Schema.check > Schema.makeFilter` 3, `Ref.get > Effect.map`
3, `Effect.yieldNow.pipe > …` 2). 08 §5's row now says so. The fixture's comment above it still says "no shape" (fix with step 3).

**Proofs, the coder's.** Workspace before (old `outline.rs`, new tests) 604 / 20 failed / 13, after 624 / 0 / 13. `cli-c-close outline` =
`cli-w1c-2 outline --former` on 1,677 · 1,498 · 2,305 · 11,884 · 600 files, 0 differ. Against `cli-w1c-1`: every line gone lies inside a
new nested holder, and no `wrappers:` line outside one changed. New `const` holders, non-test (§7 in brackets): server 103 (108), packages
41 (41), web 21 (21), vscode 3 (3), compiler 0; with class properties and literal members, all files: 202 · 69 · 27 · 9 · 0. Renames, all
files: 24 · 1 · 166 · 0 · 0 (web: 159 of them step 1's bare store actions, now under their store). Top chains: `Layer.unwrap > Effect.gen`
26, `Layer.effectDiscard > Effect.gen`, `Ref.get.pipe > Effect.map` 13, `create > persist` 8 (web).

**V-NOC** (reviewer, 395 files): former names equal, 0 differ. Against `cli-w1c-1`: **9** new holders, exactly §7's nine stores
(`create, devtools` 6, `create, devtools, immer` 3); **67** lines gone, all Methods, each back as `<store>.<locals>.<name>` in its file:
**16** renamed from the rule before W1 (the methods of `useWalkthroughStore`; §7 said 16) and **51** of step 1's bare actions (§7 said 51).
`--renames` 23 → 39.

**Reviewer:** TypeScript workspace 624 passed, 0 failed, 13 ignored (my run on `18b4998`).

## W1c steps 3 and 4: every new def led to, the proofs on real code (`ee5334d`; reviewed 2026-12-07)

**Step 3** (`ee5334d`, tests only). The proof 3 test is now `every_def_without_a_former_name_is_led_to_by_the_body_it_is_written_in`:
it visits every def `former_names` does not list for its file, which is exactly what this release adds (W1's wrapped defs, D87's two
kinds, D88's nested holders), with no syntax guess. `LED_TO` 14 → 21 (`member-call` `makeA.<locals>.load`, `member-store`
`useCount.<locals>.inc`, `file-entry` `useStore.<locals>.inc`, `member_declared_type` `makeL.<locals>.load`, `member_returned`
`make.<locals>.load`, `make.<locals>.nested.deep`, `makeSet.<locals>.inc`); `IN_A_CLASS_BODY` 2, unchanged; none not led to. The fixture
comment above `a.pipe(ns.map(…))` now says it is a nested wrapper (same length, no offset moved). Workspace 624 / 0 / 13.

**Step 4**, W1 (`sweep-w1`, `lib-w1`, built at `0920271`; `coverage.rs` unchanged since, `sweep.rs` only the dump, already in `sweep-w1`)
against W1c (`sweep-w1c`, `lib-w1c` at `ee5334d`). Layer off, depth 1, `TS_SWEEP_FILE_CODE=1`. **T3's server ran with its dependencies**
for the first time (root `corpus/t3code-effect/apps/server`, file `src/bin.ts`, `node_modules` at the repo root; peak about 1 GB).
V-NOC by the reviewer (file `src/pages/Dashboard.tsx`).

| | effect-probe | compiler | T3 server | V-NOC |
|---|---|---|---|---|
| proof 4: call-like nodes scanned, before = after | 28 | 50,750 | 341,285 | 7,656 |
| proof 4: missed, before / after | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| proof 5: call lines, before = after | 28 | 50,764 | 344,674 | 6,570 |
| proof 5: call lines whose target changed (§8 row 3) | 0 | 13 | 948 | 1 |
| passed lines, before → after (none removed) | 9 → 9 | 5,771 → 5,905 | 9,078 → 10,979 | 587 → 696 |
| defs (graphs made) | 12 → 12 | 12,174 → 12,296 | 19,983 → 21,643 | 2,047 → 2,153 |
| distinct defs the added passed lines reach | 0 | 122 | 1,660 | 106 |
| contexts | 20 → 20 | 46,785 → 47,117 | 44,667 → 48,742 | 4,041 → 4,261 |
| time, all graphs | 13 → 5 ms | 1.10 → 0.95 s | 14.0 → 13.6 s | |

**Only the owner moved.** Every changed call line (recounted by the reviewer with `comm` on the sorted splits, compiler and T3) keeps its
file and offsets and goes from `unresolved function_typed_value` to a def: §8 row 3, a call the engine resolves to the property. The
compiler's 13 are `nodeBuilder.typeToTypeNode(…)` and its siblings in `checker.ts`, reaching the arrows of the literal `createNodeBuilder`
returns; T3's include `expo.stop(sessionId)` → `stop:` in `ExpoApi.ts`; V-NOC's one is `toggleCoverage()` in `NodeCodeView.tsx`, reaching
the arrow `useCoverageHighlight` returns. **Every new def is led to**: distinct targets of the added passed lines equal the new defs on
every project (122, 1,660, 106), none reached by a passed line before. `decl_not_in_outline` and `engine_kind_unhandled` 0 everywhere.

**Proof 6, read by hand** (reviewer, `cli-w1-4a` against `cli-w1c-2`). V-NOC `TaskDetailPanel`, depth 2: identical (130 lines): a
component reaches a store action through a selector, which this step does not claim (§9; S3's). V-NOC `useTabStore.ts`: before, `no def
named useTabStore`; after, `useTabStore` ▸ its six actions `[Passed]` ▸ their calls (`handleNodeSelection` ▸ `codeApi.getLineage`,
`resolveLineageFromPath`). T3 `src/workspace/LayoutCommandApprovals.ts`: `make.<locals>.isApproved [Passed]` (`wrappers: Effect.fn`, in
`return LayoutCommandApprovals.of({…})`) is drawn under `make`, and `commandHash` ▸ `failed` moved from `make` under it; passed 4 → 5.

**Proof 7, cost** (coder). The outline of vscode `src` (11,881 files, three runs, median): 28.15 s → 28.28 s, 205,045 → 207,984 lines.
Cold request on T3's server, layer on, depth 3: `src/server.ts` 2.45 s / 621 MB → 2.49 s / 610 MB (tables 52 → 206, frontier 4 → 86: more
defs reached); `src/auth/EnvironmentAuth.ts` 0.26 s / 464 MB → 0.27 s / 465 MB. No cost seen. Not run: proof 5 with the layer on.

## What the spikes decide

- **W2 (links by name) has its evidence.** The three classes can be read from the wrapper's declaration with public items, per call,
  in well under a millisecond. Class 1 is the engine's own answer already (the signature's declaration is the wrapped function). The
  design is `10-w2`, after the owner answers Q-WF5.
- **W3 (services) has its mechanism.** `provide_implementations` finds a class method, an annotated literal, a passed literal, a returned
  literal and a shorthand naming a wrapped function, and lists 68 of V-NOC's 83 bodiless member calls. The design is after Q-WF6,
  and starts from the 15 it does not list.
  **2026-12-05 (D82): not built.** The mechanism works, and the owner chose not to search: W3 is step S4 of
  `docs/03-typescript/14-stubs/`, which follows the value through a stub row. The 15 sites it did not list are conditions C15, C18
  and TC6's there.
- The spike folders `languages/typescript/spikes/w0-*` are removed in the commit that writes this file.
