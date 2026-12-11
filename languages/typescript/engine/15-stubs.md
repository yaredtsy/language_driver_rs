# Stubs: what the engine says (S0, S2)

Part of `languages/typescript/ENGINE.md`. The plan is `docs/03-typescript/14-stubs/`; S0 is [`04`](../../../docs/03-typescript/14-stubs/04-s0-measure-and-spikes.md).
One spike workspace, `languages/typescript/spikes/s0-stubs/` (one binary, subcommands `census`, `resolve`, `imports`, `keys`,
`ground`), built in six sittings: `42a4744` (1), `2ac2469` (1b), `327c226` (2a), `1fb9f70` (1c), `7523508` (2b), `d76514c` (2c). It is
deleted in the commit that writes this file. Pin `13a31a4`. Reviewed and run by the supervisor, 2026-12-05 and 2026-12-06.

**Projects.** A fixture (fake package `lib` and `@types/react` under `node_modules`, files `r01`–`r14`); `corpus/effect-probe`
(effect 4.2.0); `corpus/t3code-effect` (a worktree of T3 Code `450925de` with links only: `node_modules/effect` → the probe's effect
4.2.0, the 30 workspace packages `@t3tools/*` that `apps/server` imports → their folders, and, from 2026-12-06, `@types/node` and
`undici-types` → V-NOC's copies, `@types/node` 24.10.0 where T3 pins 24.12.4; 488 MB); V-NOC's frontend (`tsconfig.app.json`,
through a scratch `tsconfig.json` that `extends` it, because the spike reads `<dir>/tsconfig.json` and V-NOC's is solution-style).
T3 numbers say whether they are before or after the `@types/node` link. "T3 server" is the program of `apps/server/tsconfig.json`:
its sites include the linked workspace packages' files, which resolve as project code (their real path has no `node_modules`).

## Spike 2: a row finds its function (the gate)

**Question** (`04` §4). Can `module` + `name` be resolved to the library's declarations at the pin, and a call matched to them,
whatever the import looks like?

**Answer: yes.** All eleven fixture cases work with public items only; nothing was patched and nothing reads the text of a `.d.ts`.

| Case | Result |
|---|---|
| `lib/Tools id` (deep module) and `lib Tools.id` (main file) | the same declaration; 5 sites through five spellings (namespace import, named, renamed, namespace re-export, deep import) |
| a module only re-exported (`lib/Hidden`) | found through the resolver |
| a module not in the program (`lib/Unused.d.ts` on disk, nothing imports it) | `idle` |
| a missing name (`lib/Tools nope`) | `broken` |
| overloads | every overload (3 declarations) |
| a member of an interface (`Svc.of`) and of a class (`Box.put`) | found, 1 site each |
| curried (`keep`, `keep()`) | `keep()` matched at `keep(n)(f)` and not at `keep(n)` |
| `@types/react` (`export = React; declare namespace React`) | the row name is the export path: `react useCallback` matches `React.useCallback(…)` and `useCallback(…)`; `react React.useCallback` is `broken` |
| a global (`typescript:lib JSON.stringify`) | 2 declarations, no import |
| a `[[type]]` target (`lib Key`) | the interface; `Tag: Sub extends Key` → extends it (base types), assignable; `program` → no |

**Engine items** (all public at `13a31a4`): `Program::get_resolved_modules`, `Program::get_source_file`, `Program::options`,
`Program::is_source_file_default_library`, `Program::get_resolved_module_from_module_specifier`; `tsrs_module::new_resolver` with
`ResolverOptions` and a `ResolutionHost` written in the spike (about 8 lines), `resolve_module_name`; `Checker::get_exports_of_module_exported`,
`get_aliased_symbol`, `get_merged_symbol_exported`, `get_global_symbol_exported`, `get_symbol_of_declaration_exported`,
`get_symbol_at_location_exported`, `get_shorthand_assignment_value_symbol`, `get_declared_type_of_symbol_exported`,
`get_type_of_symbol_exported`, `get_base_types_exported`, `get_base_constructor_type_of_class_exported`, `get_apparent_type_exported`,
`get_properties_of_type_exported`, `is_type_assignable_to_exported`, `get_signatures_of_type_exported`, `get_resolved_signature_exported`,
`get_type_at_location`; `Signature::declaration`; `Symbol::exports`, `Symbol::members`, `SymbolTable::lookup`, `SymbolTable::for_each`
(`tsrs_ast/src/symbol.rs`); `SourceFile::symbol`, `SourceFile::imports`; `Node::body`, `Node::module_specifier`, `Node::attributes`,
`Node::initializer` (`tsrs_ast/src/ast.rs`; `initializer()` and `attributes()` **panic** on a kind that has none: guard by kind);
`tsrs_ast::is_static`, `is_var_const`.

**Time.** 100 pairs (the 100 most-used `effect` names of T3's server) resolve in 29 ms, all 100 matched, 76,847 sites. A declaration
lookup with its climb: 16–17 µs a site on T3, 61–137 µs on the small projects. Loading T3's server program: about 0.2 s; scanning its
sites: about 7 s.

### The call side: three routes measured, one kept (`03` §3.2, decided by the plan's author in `7d765ba`)

| Route | Rule | Result on T3's server |
|---|---|---|
| the climb (the plan as first written) | from the call's resolved signature up to its exported declaration | **fails on Effect's real types**: `fn` is `fn.Traced & { (name…): fn.Traced }`, `fn("x")(f)` resolves to a signature of the type alias `fn.Traced`, so `effect/Effect fn()` matched 0 of 3,728 |
| by the signatures | the chain's first call resolves to a signature declaration of the export's type; `()` counted in the text | `fn()` 3,728 of 3,728, but **two exports of one type claim the same calls**: `fnUntraced` and `fnUntracedEager` 838 each; on V-NOC the call signature of `React.ExoticComponent` makes every `memo`/`forwardRef` component of every package a spelling of all 365 JSX sites; `Schema.Class` lists 214 |
| **by the name** (kept) | the base callee's **name** → `get_symbol_at_location_exported` → `get_aliased_symbol` → one of the row's declarations; `()` counted in the text | `fn` 3,755, `fn()` 3,728, `fnUntraced` 838, **`fnUntracedEager` 0**, `gen` 2,120, `map` 1,667, `flatMap` 1,423, `mapError` 2,109: the plan author's numbers, exactly |

By the name finds fewer than by the signatures only where the function is held by a project name (`const k = keep("x"); k(f)`,
`const { id } = Tools; id(f)`): T3's server 12,996 such sites, all class 3 by the signature. An element access called in place (`Tools["id"]` with the argument `f`): the checker gives `id`'s
symbol, so an element access with a literal key is a name. A **derived** row (classes 1, 2, R) stays on the resolved signature.

### Which module a row names (`03` §3.3a, decided in `7d765ba`)

The module that **declares** the function, or the public module that re-exports it when the package does not let that file be
imported. Measured: a row on a main module (`effect Effect.gen`) is idle on the probe (only `effect/Effect` imported) and matched on T3's
server (2,120 sites) only because files of `packages/contracts` import `effect`. **The `[check]` S2 owes** (how a declaring file nobody
imported by name is spelled), sized by the census's `base` column, `?` = no known specifier resolves to the declaring file:

| | library sites by name | `?` sites | `?` lines | largest |
|---|---|---|---|---|
| T3 server (before `@types/node`) | 111,551 | 11,016 (9%) | 75 | `Pipeable.pipe` 10,391 (an inherited member; `effect/Pipeable` is never imported) |
| V-NOC | 2,383 | 668 (22% of named library sites) | 126 | `zustand StoreApi.getState` 71, zod schemas, `@tanstack/react-query` `useMutation` 36 and `useQueryClient` 39 (declared in `build/modern/*.d.ts`, imported as the package) |

The spike does not implement the "public module that re-exports it" fallback; on V-NOC that fallback is most of the case.

## Spike 1: the census

**Question** (`04` §3). Which library declarations does the code call, how, and how many are answered by their types alone?

Flags are read **at the site, by syntax**: `C` (the call is itself called) and `M` (a member of it is read) do not follow a value held
by a name; `H` marks the holding. `N` is an argument that names a project function, class, or a `const` holding an arrow, a function, a
class or a call with a function argument.

| | sites in project files | outside the project | different declarations | class 1 / 2 / R / 3 (sites) | F or N | C or M | no declaration | time, peak |
|---|---|---|---|---|---|---|---|---|
| Effect probe | 28 | 24 | 15 | 1 / 3 / 2 / 18 | 10 | 5 | 0 | 0.2 s, 60 MB |
| T3 server (links, no `@types/node`) | 180,633 | 135,673 | 1,390 | 368 / 4,601 / 7,247 / 123,457 | 46,637 | 15,778 | 7,452 | 16.7 s, 537 MB |
| T3 web (React not installed) | 130,322 | 44,482 | 1,051 | 21 / 139 / 611 / 43,711 | 14,609 | 4,031 | 47,481 | 2.8 s, 589 MB |
| V-NOC | 7,387 | 3,870 | 341 | 103 / 23 / 372 / 3,372 | 1,339 | 303 | 1,170 (`div` 611, `span` 204) | 3.2 s, 475 MB |

Classes by name, as the plan expected: `useCallback` 87 (1), `useEffectEvent` 8 (1), `useMemo` 85 (R), `useShallow` 23 (2) on V-NOC;
`Effect.fn` called as `fn("x")(f)` resolves to `fn.Traced` (class 2, 3,755 first calls), `fnUntraced` 838 (2) on T3's server. Calls of
a made function resolve to the library too: `fn.Traced` depth 1 = 4,478 (`record(…)` on a holder of `Effect.fn`).

**Names with forms** (more than one signature declaration under one count of `()`): T3's server 116 of 1,330 names (Effect's two-way
functions: `map`, `flatMap`, `mapError`, `orElseSucceed`, `andThen`, `tap`, `catch`, … each `self`-first and `self`-last; `Effect.fn` 2
lines at `()`=0 and 6 at `()`=1), V-NOC 9 of 541 (`useState`, `useRef`, `Array.filter`, zustand `create` at `()`=0 and 1).

**T3's own packages.** `apps/server` imports: before the links 8,257 resolved, 2,426 not (`@t3tools/contracts` 693, `shared` 666,
`provider-core` 305, …); after linking 30 packages 10,119 and 564 (`@effect/vitest` 120, `@effect/platform-node` 72, `node:*`). The
analyzer itself (`cli-w1-4a`) draws a call into such a package, outside the analysis root, as `External` with a relative **path** as the
package (`../../packages/shared/src/symlink.ts`), not as a def. Not a stubs matter; its cause was not looked up.

## Spike 4: keys

**Question A** (`04` §6). Where is a key bound? By declaration, not by word. T3's server (all files, tests counted as tests):

| | keys | bound in own file | only elsewhere | none | with a test bind |
|---|---|---|---|---|---|
| `Context.Service` classes, the text script's 239 | 239 | 229 | 8 | 2 | 192 |
| the same, by the checker | 239 | 229 | 8 | 2 | 192 (0 of 239 keys differ) |
| `Context.Service` in the linked workspace packages | 60 | 48 | 8 | 4 | 15 |
| V-NOC React contexts | 6 | 6 (`<X.Provider value>`, 4 object literals) | 0 | 0 | 0; read by 6 `useContext` |

Binds on T3's server by callee: `Layer.mock` 2,014, `Effect.provideService` 1,007, `Layer.effect` 592, `Layer.succeed` 436,
`Context.add` 18, `Context.make` 12, `Layer.sync` 8. A test bind writes the key as a member (`Layer.mock(Ns.Key)(…)`): a route by name
must take a property access. By shape of the bound value: object literal 2,487, other 696, call in place 283, wrapped-def name 282,
none 202, project call 85, function in place 40, chain 12. The candidate rule "a class extending a library call" also takes
`Schema.TaggedError` classes (960 on T3's server, 248 on its web app): **whether a class is a key comes from the bind rows**, not from
its shape.

**Question B.** At `yield* Analytics`, `yield* identity` and `yield* readFile(…)` on the probe, `[Symbol.iterator]` is one member, of
`Effect<A, E, R>` (`effect/dist/Effect.d.ts:107`, spelled `effect/Effect Effect`). The service differs by its base chain:
`typeof Analytics` → `ServiceClass<…>` → `Service<Self, Shape>` → `Key<Identifier, Shape>` (`effect/Context`) → `Effect`. **A
`[[type]]` row is matched by "the operand's type is or extends the declaration" (base types), not by the iterator.** Assignability to
the generic declared type is vacuous (free type parameters). `Analytics.of({…})` resolves to `effect/dist/Context.d.ts:96`, a method
signature of `Service` (`effect/Context Service.of`).

### Spike 4, sitting 2c: where a key read ends (`04` §6.1)

T3's server (with `@types/node`): 498 binds outside tests (316 in the key's own file); the bound value followed to an object literal
for 309, partly 2, not followed 187 (a `yield*` value 106, a call of a project function 61, a property access 11, other 9). Members
reached: 1,701: name of a def 649, wrapped function in place 523, other 235, name of a non-def 166, arrow in place 105, def by D21 or
D76 11, method 10. The 3,707 key-read calls of `ground`, by the member they end at in the own-file binds:

| Ends at | Sites |
|---|---|
| name of a def | 1,255 |
| def by D21 or D76 (members of a `const` literal returned by name: `EffectOutbox.ts`, `Method service.enqueue`) | 22 |
| wrapped function in place (`run: Effect.fn("x")(function* …)`) | 709 |
| arrow in place | 280 |
| bind value not followed | 549 |
| mixed (own-file binds disagree, or one is not followed) | 345 |
| other (data, a call with no function argument, a spread) | 259 |
| name of a non-def (interface property signatures, consts from a call, library declarations) | 147 |
| no bind in the own file | 80 |
| no such member | 61 |
| method | 0 |

**Ends at a def: 1,277 of 3,707 (34%).** Written in place, waiting for Q-ST5: 989. The probe: 1 of 1.

## Spike 5: the ground, and the analyzer's own sites

**Question** (`04` §7). Of the sites open today, where does the callee come from?

The spike's `ground` is a second program, so it was put beside the analyzer: `corpus/bin/sweep-w1` (W1's code), layer off, depth 1,
every def and file, `TS_SWEEP_EDGES`; edges de-duplicated by (file, start, end, kind); each spike site matched to its edge by file,
line and callee text; only files under the analysis root (the analyzer does not sweep others) and not tests. **The analyzer's open
sites (unresolved, `function_typed_value`), non-test: T3's server 6,246, V-NOC 473.** Library-made leaves (D56): 5,245 and 619.

V-NOC (`ground`: 7,387 sites, resolved by a project body 1,977, a library function by name 4,180, open 1,230):

| Origin (spike) | Open (spike) | Analyzer: resolved | library-made (D56) | external | unresolved `function_typed_value` | any | no edge |
|---|---|---|---|---|---|---|---|
| wrapped | 128 | 0 | 29 | 0 | 93 | 6 | 0 |
| key-read | 0 | | | | | | |
| lib-result | 639 | 0 | 586 | 0 | 53 | 0 | 0 |
| project-result | 40 | 0 | 4 | 0 | 35 | 1 | 0 |
| parameter | 312 | 0 | 0 | 107 | 201 | 3 | 1 |
| this | 7 | 0 | 0 | 0 | 7 | 0 | 0 |
| import | 48 | 43 | 0 | 0 | 5 | 0 | 0 |
| other | 56 | 6 | 0 | 0 | 23 | 6 | 21 |
| **total** | **1,230** | **49** | **619** | **107** | **417** | **16** | **22** |

The `lib-result` library-made sites are zustand stores (`create()`, 323 lib-result sites in all) and `useState` setters (246: **D56,
a library leaf; nothing for a stub to add**). `parameter` external: parameters typed by a library type (zustand `set`, React `onClick`).
`other` no edge: `import(…)` (C23). 56 analyzer `function_typed_value` sites are not in the spike's open list (not looked at one by one).

T3's server (with `@types/node`; `ground`: 180,633 sites, resolved 30,559, a library function by name 126,907, open 23,167 of which
17,736 under `apps/server` and 5,431 in workspace packages the analyzer does not sweep):

| Origin (spike) | Open under the root | Analyzer: resolved | library-made | external | unresolved `function_typed_value` | any | other |
|---|---|---|---|---|---|---|---|
| wrapped | 4,418 | 0 | 4,266 | 152 | 0 | 0 | 0 |
| key-read | 3,140 | 0 | 0 | 256 | 2,884 | 0 | 0 |
| lib-result | 1,174 | 0 | 968 | 58 | 76 | 62 | 10 |
| project-result | 548 | 0 | 5 | 144 | 206 | 167 | 26 |
| parameter | 1,451 | 0 | 0 | 151 | 864 | 396 | 40 |
| this | 16 | 0 | 0 | 0 | 9 | 7 | 0 |
| import | 1,651 | 237 | 0 | 1,272 | 140 | 1 | 1 |
| other | 5,338 | 1,776 | 0 | 147 | 1,792 | 1,569 | 54 |
| **total** | **17,736** | **2,013** | **5,239** | **2,180** | **5,971** | **2,202** | **131** |

- `external` on T3 is mostly **project code in a workspace package outside `apps/server`**: the analyzer's `External` with a path
  (3,933 such sites, non-test).
- **A parameter is not a stubs case**: a parameter nobody passed stays open by D60 (T3 2,470 before `@types/node`, V-NOC 312).
- `import` (2,088 before `@types/node`): `new` of an imported project class with a library base 1,790 (ClassDeclaration 1,407,
  namespace member 383); calls of an imported function-valued `const` 294 (W2's). Under the root such a `new` is a construct edge
  (`scripts/cli.ts:37 new ServerCliCommandExitError` → `construct scripts/cliErrors.ts:42`); from an out-of-root package, `External`.
- `other`, `new` of a project class extending a library call (2,035): **resolved**, a construct edge counted
  `inherited_constructor_unknown` (probed with `cli-w1-4a` on a scratch project, and the join agrees).
- `other`, `sql\`…\`` on `const sql = yield* SqlClient.SqlClient` (1,403): **all unresolved `function_typed_value`** (D16). A library
  service's own function: no stub gives a project target.
- **The checkout's gap, outside every percentage**: before `@types/node`, 4,016 sites of `other` were unresolved module aliases and
  names with no symbol (`node:*`, `Buffer`, `process`, `URL`, `@effect/vitest`); the link moved open from 27,467 to 23,167 and
  `other` from 10,450 to 6,682. Still unresolved after it: 1,460 alias sites (`@effect/vitest` 1,140, `effect-acp/errors` 81,
  `@opencode/client/effect` 65, `unified` 40, …).
- 20 of `other`'s residual (1,741 after the link, every 87th; the same spread as every 148th of the 2,965 before it): the layer's own
  (alias, member read, conditional of project functions) 9 (`flavor.normalizeToolCall`, `owner.repositoryUrlFromPage`,
  `createsChangeRequestsIn`, `idAllocator.derive.messageFromProviderItem`, `adapter.openSession`, `recording.encoder.evaluate`,
  `toPullRequestError`, `encodeState`, `withPullRequestViewer`); a library method on a value the spike's `base` did not name 5
  (`choices.includes`, `(…).map`, `text.startsWith`, `relative.split`, `skills.map`); the value of a project program 2
  (`agentScope.wrap`, `agent.handleAuthenticate`); the checkout's gap 2 (`client.mcp.add`, `markdownParser.parse`); a call result the
  spike did not class 1 (`sourceRuntime.close`); a construct of a class extending a property access 1 (`new GitRefsSnapshotCacheKey`).

## Spike 3: the words, tried on real sites

Not a program: the supervisor wrote the rows (drafts in the hand-off folder, `rows-draft/`) for the 30 library names with the most sites
carrying F, N, C or M on T3's server, T3's web app and V-NOC, and the examples of `02`; each row that could draw was **tried by hand on
5 spread sites**, following it to its end as if every step of the plan were built, and its edges written down (the plan author's rule
after the first row: a row that can be said and draws nothing is not ground).

| Row (as a stub would name it) | Condition | Verdict | Sites it applies to | Edges on the 5 tried |
|---|---|---|---|---|
| `react useCallback` (V-NOC) | C1 | derived, class 1 | 87 holders; 93 open calls of them | 2 (5 holders are defs; 2 called in their file, 3 returned from a hook: TC6) |
| `react useEffectEvent` (V-NOC) | C1 | derived, class 1 | 8 holders | 4 (4 called in place, 1 passed as a prop) |
| `effect/Effect fn()` (T3 server) | C2 | derived, class 2 | 3,728 makers; 4,266 calls of holders under the root | 11 (3 holders are defs with 3, 5 and 3 calls; 1 not held; 1 `signal: Effect.fn(…)` in place: Q-ST5) |
| `effect/Effect fnUntraced` | C2 | derived, class 2 | 838 | not tried: the same shape as `fn()` |
| `react memo`, `react forwardRef` (V-NOC) | C3 | written: `flow arg0 -> return`; `wraps return wraps arg0` | 22 JSX sites of 20 components, today `react memo()` leaves | 5 (each to the named function inside, a def; the tripwire's verdict on a component type was not run) |
| `react useMemo` (V-NOC) | C5 | derived, class R | 85 holders | 0 (all 5 compute data) |
| `zustand/react/shallow useShallow` | C1-like, class 2 | derived | 23 | 0 (the selector feeds a store call: C15) |
| `effect/Effect gen`, `sync` (T3) | C6 | written: `arg0.return.result -> return.result`; `arg0.return -> return.result` | 2,120; 563 | 0 by the row itself (a program is not called; its value reaches S4's binds, measured in 2c) |
| `effect/Effect map`, `flatMap`, `mapError`, `orElseSucceed` (T3) | C8 | written, R+ (S3) | 1,667; 1,423; 2,109; 1,001 | 0 (all 5 inside `.pipe(…)`, values are data): **needs a word: the chain (C9)**; and each has two forms (self first / self last) |
| `zustand create()` (V-NOC) | C15 | written, one sentence missing | 9 stores, 242 selector calls, 80 `getState` | 0 (3 select data; 2 end at store actions that are not defs): **out of this plan, Q-ST5**; "needs a word: a form of a step" (`store(sel)` 242 / `store()` 11) |
| `@tanstack/react-query useMutation` (V-NOC) | C16 | written with `wraps` between members | 36 | 0 (5 of 5 `mutationFn` are arrows in the options literal: not defs, Q-ST5) |
| `effect/Effect provideService`, `effect/Ref get` | C14, C17 | never in this plan | 658; 853 | — |
| `effect/Schema TaggedError` and the schema constructors (`NullOr`, `optional`, `Array`, `Struct`), zod schemas | — | nothing to say (a `new` of the class is already a construct) | 960; 3,571; 4,954; 1,319 | — |
| `typescript:lib Array.map`, `filter`, `find`, `some`, `forEach`, `flatMap`, `sort`, `Promise.then`/`catch`, `setTimeout`, `requestAnimationFrame`, `react useEffect`, `effect/Effect forEach` | C20 | nothing new to say: a function written in place is the def around it's, a named one is handed over today | V-NOC `Array.map` 137, `useEffect` 85; T3 `Array.map` 1,242 | 0 (`Array.map`: 3 arrows in place, 2 named functions already handed over; `useEffect`: 5 arrows in place) |
| string, number, set, map, `JSON`, `Math`, `RegExp`, `effect/Path`, socket emitter `on`/`off` methods | — / C22 | nothing to say | most of the rest of each top 30 | — |
| `effect/reactivity Atom.make` (T3 web) | C6 | written, R+ | 218 | not tried: React is not installed in the checkout, so the reads cannot be followed |

**By verdict**, over the three top-30 lists: most names are bundled-library methods and schema or data functions (nothing to say)
or C20 consumers (nothing new to say); the derived ones are `useCallback`, `useEffectEvent`, `useMemo`, `useShallow`, `fn`/`fn()`,
`fnUntraced`; the written ones are those of the table. A count by verdict weighted by sites was not made.
**Rows that drew an edge on their 5 sites: `useCallback`, `useEffectEvent`, `Effect.fn()`, `memo`/`forwardRef`.** Three are derived;
`memo`/`forwardRef` is the one written row that draws.

**Needs a word** (for the plan's author, not invented here):
- **the chain**: `x.pipe(f, g)` is `g(f(x))` (C9): every C8 row on T3 is written inside a `pipe`;
- **a form of a step**: `store(sel)` against `store()` (242 / 11), the made function's own two forms;
- **a form of the row's own call**: Effect's self-first / self-last functions (116 names with forms on T3); every one tried draws 0.

**A row that would draw an edge the engine's type at the site refuses**: none found among the tried; the tripwire was not run on any
of them (memo's component type against the inner function's type is the case to run first, at S3 or W2).

## What S0 decides

| Answer | Result | So |
|---|---|---|
| spike 2: rows resolve, calls match | yes, by the name (`7d765ba`) | S2 is built as `06` says; the declaring-module spelling is a `[check]` with a size (V-NOC 22% of named library sites) |
| spike 1: derived classes cover most sites where a function goes in | on V-NOC and T3, every row that drew an edge but one is derived | few rows to ship; W2 needs no written row for Effect |
| spike 3: v0 writes the top of the list | yes, except three needs-a-word items, none on a row that draws | Q-ST2 can be asked |
| spike 4 A: keys bound in their own file | 229 of 239 (T3), 6 of 6 (V-NOC); rule (a) fits 98% of key-read sites | Q-ST1 (a) |
| spike 4 B: a key told from a program | by the base chain, not by `[Symbol.iterator]` | `[[type]]` rows stay, matched by "extends" |
| spike 4, 2c: a read ends at a def | 1,277 of 3,707 on T3 (34%), a floor | S4 stays (`09` §2a); the rest waits for Q-ST5 and TC6 |
| spike 5: the ground | the analyzer's open sites: T3 6,246, V-NOC 473; of T3's, 2,884 are key reads | S4 is T3's largest; on V-NOC the largest groups are parameters (D60, not stubs) and wrapped holders (W2) |

## S2: what the analyzer calls (built)

Plan: [`06`](../../../docs/03-typescript/14-stubs/06-s2-finding-the-function.md). Built `62611de`..`4260788` (2026-12-08 to 2026-12-10), pin
`13a31a4`, all of it in `sem/stubs.rs` and `sem/missing.rs`. Every item is public at the pin; nothing is patched and no `.d.ts` text is read
(the one text read is `skip_trivia` for a declaration's line).

| For | Engine items |
|---|---|
| a row's module → a file | `tsrs_module::new_resolver` with `ResolverOptions` and a `ResolutionHost` written in `sem` over the program's `CompilerHost` (`Program::host`) and `tsrs_vfs::FS`; `Program::get_default_resolution_mode_for_file` (the entry file's mode: CommonJS or `RESOLUTION_MODE_ESM`); `Program::options`, `Program::get_source_file` |
| a row's module → an ambient module (`declare module "fs"`) | `Checker::try_find_ambient_module_exported`, asked **before** the resolver: the resolver finds `@types/node`'s `index.d.ts` for `"fs"`, which is not a module |
| a row's name → declarations | `SourceFile::symbol`; `Checker::get_exports_of_module_exported` (for `export =`, the exports of its target); `get_aliased_symbol`, `get_merged_symbol_exported` (an alias is resolved before merging, also for a one-part name: the bug of step 6); a member: `Symbol::exports`, then `get_type_of_symbol_exported` + `get_property_of_type_exported` |
| a global (`typescript:lib`) | `Checker::get_global_symbol_exported(name, SymbolFlags::All, None)` |
| a call → its row | `Checker::get_symbol_at_location_exported` on the base callee's name (`symbol_of_callee` in `sem/resolve.rs`, shared with the `External` edges); for `Tools["id"]` asked at the string literal |
| the derived classes | `Checker::get_signature_from_declaration_exported`, `get_signatures_of_type_exported` (`SignatureKind`), `get_return_type_of_signature_exported`, `get_type_of_symbol_exported`; `TypeFlags` |
| `stubs missing`: a declaration → a module a row can name | `tsrs_modulespecifiers::get_module_specifiers` (module symbol, checker, options, the entry file, the program, `UserPreferences::default()`, `ModuleSpecifierOptions::default()`, `false`). **A direct dependency from step 6**, the same rev `tsrs_compiler` pulls in (one lock line) |
| a declaration's line | `tsrs_scanner::skip_trivia` from the node's position |

From S0's list, not used by S2: `get_declared_type_of_symbol_exported`, `get_base_types_exported`, `get_base_constructor_type_of_class_exported`,
`is_type_assignable_to_exported` (a value of a `[[type]]` by "is or extends" is S4's), `get_resolved_signature_exported` (a call is matched by the
name, S0's decision; a derived row reads the declaration's signature).

**What the engine answers, checked in S2:**

| Question | Answer |
|---|---|
| `get_module_specifiers` for a file the package's `exports` hides (03 §3.3a `[check]`) | a **relative path** (`../node_modules/pkg/internal/impl`), not a name a row can use; for a package's main file, the bare name (`pkg`) |
| the same for a package inside another's `node_modules` | `b/node_modules/a`: a row with it matches, but nobody imports it; dropped |
| `get_module_specifiers` for a bundler chunk | the chunk's path (`@vitest/runner/dist/tasks.d-C7UxawJ9.js`), which exports names under minified aliases (`beforeEach as l`): plain names are tried in every module before any export's alias |
| `@types/react` (`export = React; declare namespace React`) | the declaration's name is `React.useState`; the export path a row writes is `react` · `useState` (S0); `stubs missing` drops leading parts until a row would match |
| a function declared in one package and exported by another (`QueryClient` in `@tanstack/query-core`, imported as `@tanstack/react-query`) | the specifier names the declaring package, which the project may not import; any other bare import of the project whose exports reach it is tried |
| a global a package declares (`process.cwd`, `Buffer.from`), a member of a type no module exports (`useForm()`'s `handleSubmit`) | no module reaches it: printed with its path and `(no module a row can name)` |

**Measures** (release binaries; `/usr/bin/time -l`, peak memory footprint). Projects as in S0: V-NOC's frontend (`src/main.tsx`), T3's server
with Effect linked (`src/bin.ts`).

| | V-NOC | T3 server |
|---|---|---|
| `stubs check`, no rows / the two shipped rows (`dd9233f`) | 0.21 / 0.07 s, 109 / 111 MB | 0.40 / 0.19 s, 454 / 458 MB |
| `stubs missing` (`4260788`) | 98 lines, 2 with no module; 153 MB | 1,023 lines (145,521 sites), 74 with no module; 7.2 s, 1.30 GB |

Matching is not measurable with two rows (the difference is under the cold/warm noise of opening the program). `stubs missing` costs what
the checker costs to resolve every call of the project; how it got there (6c's search at 3.0 GB, 6d's per-module index) is in `06` §6.

## W2: a call of a wrapped name (built)

Plan: [`07`](../../../docs/03-typescript/14-stubs/07-w2-links-by-name.md). Built `8a10c1c`..`694bc01` (2026-12-10), pin `13a31a4`, in
`sem/handed.rs` (`wrapped_named`, `carrying_calls`, `wrapping_calls`), `sem/resolve.rs` (`callee_found`, `fits`), `sem/flow.rs`
(`expr_of`, `pass_to`) and `sem/mod.rs` (`FileDefs::wrapped_by_name`, `Sem` owns the stubs). No new engine item; what each part asks:

| For | Engine items |
|---|---|
| the name's symbol | `get_symbol_at_location_exported`, `get_shorthand_assignment_value_symbol` (a shorthand `{ record }`), `get_aliased_symbol`, `Symbol::declarations` (as `functions_named`) |
| the walk up from the def's function to the holder | `Node::parent`, the call's arguments (`view::arguments_of`), `view::initializer_of`; no type is asked |
| each wrapper's row | `row_at` (S2's items above) |
| the tripwire, by the holder's type | `get_symbol_of_declaration_exported` on the holder declaration, `get_type_of_symbol`, `get_type_at_location` on the callee, `is_type_assignable_to_exported` (as before W2, on another node) |

**Engine answers found while building W2.**
- `declarations_of` (the port of the call hierarchy) answers nothing for a `const` whose initializer is a call, and the checker's resolved
  signature names the function **inside** the wrapper (a class-1 wrapper instantiates `T` with it), which is no valid call-hierarchy
  declaration: so a call of a wrapped name has no declaration from the engine, and W2 is asked right after `declarations_of` (W0's
  finding, confirmed in 07 §3a).
- A wrapped def's node is its **function** (the outline's span), so the type the checker gives it is the function's own: for an
  `Effect.fn` body, a generator function. A generator function **is** assignable to a function type returning `void`
  (`(e) => Generator<…>` to `(e) => void`), so a tripwire on the wrong node can pass by accident; a body that returns a value is what
  tells the two apart (row `wrapped-value`, 07 §8 mutation d).
- On T3's server checkout, `provider/CodexProvider.ts` cannot resolve its three imports of the workspace package
  `effect-codex-app-server` (TS2307: `t3code-effect/node_modules` does not link it). The `Effect.fn` holders there then infer
  `Effect<…, unknown, unknown>`, and tsrs reports the parameter default `= probeCodexAppServerProvider` as TS2719/TS2375. The tripwire's
  mark at `yield* probe({…})` agrees with that diagnostic. Not checked against tsc.
