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
  does not print `wrappers`: printing it waits for commit 5, which builds Python anyway). `former_names_give_the_old_outline` compares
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

## What the spikes decide

- **W2 (links by name) has its evidence.** The three classes can be read from the wrapper's declaration with public items, per call,
  in well under a millisecond. Class 1 is the engine's own answer already (the signature's declaration is the wrapped function). The
  design is `10-w2`, after the owner answers Q-WF5.
- **W3 (services) has its mechanism.** `provide_implementations` finds a class method, an annotated literal, a passed literal, a returned
  literal and a shorthand naming a wrapped function, and lists 68 of V-NOC's 83 bodiless member calls. The design is after Q-WF6,
  and starts from the 15 it does not list.
- The spike folders `languages/typescript/spikes/w0-*` are removed in the commit that writes this file.
