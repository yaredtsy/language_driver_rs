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

## What the spikes decide

- **W2 (links by name) has its evidence.** The three classes can be read from the wrapper's declaration with public items, per call,
  in well under a millisecond. Class 1 is the engine's own answer already (the signature's declaration is the wrapped function). The
  design is `10-w2`, after the owner answers Q-WF5.
- **W3 (services) has its mechanism.** `provide_implementations` finds a class method, an annotated literal, a passed literal, a returned
  literal and a shorthand naming a wrapped function, and lists 68 of V-NOC's 83 bodiless member calls. The design is after Q-WF6,
  and starts from the 15 it does not list.
- The spike folders `languages/typescript/spikes/w0-*` are removed in the commit that writes this file.
