# 03.14.2 The conditions

```
the conditions
├── 1. how to read this file, and where the sizes come from
├── 2. group I ──── a function wrapped where it is defined ─────────── C1 – C4
├── 3. group II ─── a value computed by a function that is passed ──── C5 – C7
├── 4. group III ── a value made from other values ─────────────────── C8 – C9
├── 5. group IV ─── a value stored under a key ─────────────────────── C10 – C14
├── 6. group V ──── state a library holds ──────────────────────────── C15 – C18
├── 7. group VI ─── what a library does to an object it is given ───── C19 – C20
├── 8. group VII ── what no stub answers ───────────────────────────── C21 – C24
└── 9. the table S0 fills in
```

## 1. How to read this file

A **condition** is one thing a library does with a value of the project. This file lists every one we know of, so that step S0 can
count each on real code and say how much of the ground stubs cover. A condition that S0 finds and that is not here gets a number and a
row here.

**Answer** says what would resolve the condition:

| Letter | Meaning |
|---|---|
| **D** | derived: the function's own types say it. No file |
| **R** | a row, in the words of [03](03-the-design.md) §2 |
| **R+** | a row can say it, and the layer needs a phase that is not built (named in the row) |
| **W** | it needs a word the first format does not have |
| **L** | not a stub: project code, which the layer reads (named phase) |
| **N** | never, or not a value |

**A row needs a def at its end** (added 2026-12-06, after the first row of spike 3 was tried by hand). A stub adds an edge, never a
def ([01](01-the-idea.md) §4, rule 1). So every **R** and **R+** below holds only where the function the value ends at **is a def**
by the outline's rules (D21, D76). Where it is an anonymous function, a row followed to its end changes the site's reason from
`function_typed_value` to `anonymous_function_called` (`policy.md`, row `callback-two-arrows`; D58; read there, not run for these
cases) and draws nothing. Which
functions are not defs today, and are exactly what these libraries are given:

| Written as | A def today | Seen in |
|---|---|---|
| `const record = Effect.fn("x")(function* () {…})`, then `return { record }` | yes (D76) | the Effect probe; T3 server: 2,118 lines `const … = Effect.fn…(` (text) |
| `return Svc.of({ isApproved: Effect.fn("x")(function* () {…}) })` | **no**: the literal is an argument, no `const` holds it (D21 (2)) | T3 server: 544 lines `name: Effect.fn…(` (text). Run on `workspace/LayoutCommandApprovals.ts` with `cli-w1-4a outline`: `make` is a def, `isApproved` is not |
| `create<S>()((set) => ({ load: () => … }))`, and a slice `(set) => ({ clearFocus: (id) => … })` | **no**: D21 (2) names these stores and keeps them out | every store of V-NOC (9, the supervisor's count) |
| `useMutation({ mutationFn: (x) => api.save(x) })` | **no**: an arrow in an argument literal. Its calls are drawn under the function that writes it | not counted |

So a site count below is the most a condition can give. For C11 the count of sites that end at a def is in
[09](09-s4-keys-and-services.md) §2a (34% on T3's server, a floor), and whether such functions become defs is question **Q-ST5**
([11](11-steps-and-decisions.md) §3). It is a question about names, so it is not answered in this plan.

**Sizes.** Unless a row says otherwise, a size is a **text count made on 2026-12-05**: a pattern such as `Effect.fn(` matched in every
`.ts` / `.tsx` file that is not a test, a `.d.ts`, or under `node_modules`. Text cannot tell an import alias or a shadowed name, so read
them as sizes, not counts. "spike A", "spike B" and "W0" are the checker's or the parser's counts in
[`languages/typescript/engine/14-wrapped.md`](../../../languages/typescript/engine/14-wrapped.md) and
[`13-wrapped-functions/07`](../13-wrapped-functions/07-w0-measure-and-spikes.md). Codebases: T3 Code `apps/server` and `apps/web`
(`450925de`, no dependencies installed), V-NOC's frontend, vscode `src`.

## 2. Group I: a function wrapped where it is defined

The def exists since W1 (D76): `const record = wrap(f)` names the def `record`. What is missing is the **call of the name**:
`record("x")` is a library leaf today.

| | Condition | Example | Seen, size | Answer |
|---|---|---|---|---|
| **C1** | the wrapper returns its argument, and its type says so | `useCallback(f, deps)`, `useEffectEvent(f)`: `<T extends Function>(callback: T, deps): T` | V-NOC 95 calls (spike A, class 1). T3 web `useEffectEvent` 127 | **D** |
| **C2** | the wrapper returns a function with the same parameters, and its type says so | `Effect.fn("x")(f)`, `Effect.fnUntraced(f)`, `debounce(f)` | T3 server `Effect.fn` 2,779 and `Effect.fnUntraced` 501; 3,788 calls of such a name in its own file (W0's `links` script). V-NOC 0 (spike A, class 2) | **D** |
| **C3** | the wrapper keeps the function, and its type does **not** say so | React's `memo(C)`, `forwardRef((props, ref) => …)` | V-NOC `memo` 14, `forwardRef` 7 (spike A, class 3). T3 web `memo` 82 | **R** (`flow`, `wraps`) |
| **C4** | the wrapper is the project's own | T3's `useStableCallback` (292), `McpToolAccess.reads(…)` (about 76, W0); vscode's `createSingleCallFunction` | as listed | **D** when its declaration shows class 1 or 2 (the rule reads any declaration, a project's too); else **L** (TC6 reads its body) |

## 3. Group II: a value computed by a function that is passed

The name holds a value, not the function. What is missing is **the value**: `sorted.map(…)`, `const api = yield* make`.

| | Condition | Example | Seen, size | Answer |
|---|---|---|---|---|
| **C5** | it returns what its argument returns | `useMemo(() => v, deps)`: `(factory: () => T, deps): T` | V-NOC `useMemo` 77 (spike A: class 3 by today's rule) | **D** with one more class to derive ([03](03-the-design.md) §5); **R+** needs TC6 to know what the function returns |
| **C6** | it makes a program from a function | `Effect.gen(function* () { …; return v })`, `Effect.sync(() => v)`, `Effect.suspend`, `Effect.promise`, `Atom.make((get) => …)` | T3 server `Effect.gen` 1,696 (464 held by a name, W0), `Effect.sync` 408, `Effect.suspend` 156. T3 web `Atom.make` 160 | **R+** (`flow` with `.result`); needs TC6, and a generator's `return` |
| **C7** | running a program gives its value | `const v = yield* program`, `await promise` | T3 server: 186 `yield*` of an `Effect.gen` name in its own file (W0) | **L**: TC6 already says `await e` is `e`'s value; S3 says the same of `yield* e` |

## 4. Group III: a value made from other values

| | Condition | Example | Seen, size | Answer |
|---|---|---|---|---|
| **C8** | a combinator whose result is one of its inputs' | `Effect.tap(e, f)`, `Effect.mapError`, `Effect.withSpan`, `Effect.ensuring`, `Effect.provide(layer)`: the program's value is unchanged. `Effect.map(e, f)`, `Effect.flatMap`, `Effect.andThen`: it is what `f` returns | T3 server `Effect.mapError` 1,627, `Effect.map` 1,138, `Effect.flatMap` 981, `Effect.orElseSucceed` 800, `Effect.andThen` 583, `Effect.tap` 199 | **R+** each (S3). Many, and each matters only where a function or an object passes through it: S0 counts that |
| **C9** | a chain: `x.pipe(f, g)` is `g(f(x))` | `make.pipe(Effect.map(wrap), Effect.withSpan("x"))`; a library's `pipe(x, f, g)` | not counted. `Layer.provide` 455 and most of C8 are written this way | **W**: "apply each argument to the one before" is not a flow between places |

## 5. Group IV: a value stored under a key

This is the service of Q-WF6, and React's context is the same shape.

| | Condition | Example | Seen, size | Answer |
|---|---|---|---|---|
| **C10** | bind: a value is stored under a key | `Layer.effect(Key, program)`, `Layer.succeed(Key, obj)`, `Layer.sync(Key, () => obj)`, the curried `Layer.effect(Key)(program)`; React `createContext(default)` and `<Ctx.Provider value={v}>` | T3 server `Layer.effect` 269. V-NOC `createContext`: not counted | **R+** (`key(…)`), S4 |
| **C11** | read: the value under a key is taken out | `const a = yield* Key`, `useContext(Ctx)` | T3 server: about 6,400 member calls on a variable that came from `yield*` of a tag, library services included (W0). T3 web `useContext` 38, V-NOC 4 | **R+**, S4. Measured 2026-12-06 on T3's server: of 3,707 such calls on a project key, 1,277 end at a def, 989 at a member written in place (Q-ST5), 894 pass through a value not yet followed ([09](09-s4-keys-and-services.md) §2a) |
| **C12** | the shape's own constructor returns its argument | `Analytics.of({ record, flush })` | one per service implementation | **R** (`flow`); its type is `(self: Shape) => Shape`, which is not a type parameter, so it is not derived |
| **C13** | which binding a read gets when the request starts below the provider | a request that starts at `onTurn` never passes `Effect.provide(layer)` | of the 239 tags declared on T3's server: 229 have a binding **in the tag's own file**, 8 only in another file, 2 nowhere; 192 also have one in a test file. `packages`: 66 of 92 in the tag's file. `infra`: 43 of 53 | a rule, not a row: question **Q-ST1** ([09](09-s4-keys-and-services.md) §3) |
| **C14** | bind in one context only | `Effect.provideService(program, Key, obj)`, `program.pipe(Effect.provide(testLayer))` | T3 server `Effect.provideService` 465, `Layer.provide` 455 | **N** in this plan: it is the exact provider of a context (V4 of [`13-wrapped-functions/05`](../13-wrapped-functions/05-the-options.md) §5), later if ever |

A **library's own service** (`FileSystem`, `HttpClient`) is not a condition: its members are declared in the library, so the engine
answers an external leaf today.

## 6. Group V: state a library holds

| | Condition | Example | Seen, size | Answer |
|---|---|---|---|---|
| **C15** | a store: actions written in a function the library calls, read back through a selector | zustand: `const useStore = create<S>()((set, get) => ({ load: () => … }))`, then `useStore((s) => s.load)` or `useStore.getState().load()` | V-NOC: `useProjectStore` 128, `useVersioningStore` 88 and five smaller stores. Spike B's 68 found sites are store actions and props objects (not split), and 7 of its 15 misses are `getState().f()` | **N today.** The row was written and tried by hand on 5 V-NOC sites (2026-12-06, the supervisor): **0 edges**. Three sites select data. Two reach an action, and the action is an arrow in an object literal that a function returns: not a def (§1, D21 (2)). The words are enough but for one (a store called with and without a selector). Waits for Q-ST5; then it also needs S3, TC6 for a slice's return value, a spread in an object literal, and a value for the **parameter of an anonymous function** (TC7, not scheduled) |
| **C16** | an options object holds the function, and a member of the result calls it | `const m = useMutation({ mutationFn: save }); m.mutate(x)` | V-NOC `useMutation` 33, `useQuery` 5 | **R+** (`wraps` between two members), S3. An edge only where `mutationFn` is the name of a def; an arrow written in place is not one (§1) |
| **C17** | a value per place the library owns | `Ref.make(x)` / `Ref.get(ref)`; `useRef(f).current()` | T3 server `Ref.get` 543, `Ref.update` 269. T3 web `useRef` 258 | **N** for now: it is TC9 ("a value per place", not planned) |
| **C18** | a handle filled by one component and called by another | `useImperativeHandle(ref, () => ({ run }))`, then `ref.current.run()` | V-NOC: 4 of spike B's 15 misses | **W**: the key is a value passed through props, not a declaration |

## 7. Group VI: what a library does to an object it is given

| | Condition | Example | Seen, size | Answer |
|---|---|---|---|---|
| **C19** | it leaves the object alone | `console.log(o)`, `JSON.stringify(o)`, `Object.keys(o)`, `Schema.decodeUnknownEffect(S)(o)` | TC0's N5: 15 to 19% of local object literals and 2 to 9% of object parameters are handed to a library, and each is opened by the trust rule (D66) | **R** (`keeps`), S3 |
| **C20** | it calls the function it is given | `xs.map(f)`, `setTimeout(f)`, `Effect.forEach(xs, f)`, `promise.then(f)` | the largest group everywhere ([`13-wrapped-functions/03`](../13-wrapped-functions/03-the-patterns.md) §3 F) | drawn today: the function is handed over (`[Passed]`, D22), and calls inside an anonymous function belong to the def around it. A row would add only what the callback's **parameter** is (TC7, TC9). **W**, later |

## 8. Group VII: what no stub answers

| | Condition | Example | Why |
|---|---|---|---|
| **C21** | a function the library makes | `const [open, setOpen] = useState(false); setOpen(true)` | it is not project code. It stays the leaf D56 gave it |
| **C22** | a string connects two places | `on("save", f)` and `emit("save")`; a route path; a tRPC procedure name | a string, not a value (`12-context-layer/11-later.md` §5). A key by string could cover it one day; not in this plan |
| **C23** | the function is loaded by path | `const Page = lazy(() => import("./Page"))`, then `<Page />` (T3 web `lazy` 34) | the layer has no value for `import()` |
| **C24** | the library's types are not installed | T3 Code as cloned on this machine | the checker has no declaration, so no row can match and nothing is derived. Counted, never matched by text ([03](03-the-design.md) §3.4) |

## 9. The table S0 fills in

For each project, S0 ([04](04-s0-measure-and-spikes.md) §7) turns this list into one table. It is the answer to "how much ground do
stubs cover":

| Condition | Library functions | Call sites | Open sites behind it today | Answer | Covered by |
|---|---|---|---|---|---|
| C1 … C24, and one row "none of these" | how many different ones | how many calls | sites that are unresolved or a library leaf today and would get a target | D / R / R+ / W / L / N | derived · a shipped row · needs a word · the layer's own phase · never |

and one line under it: **of the project's open sites, how many fall under D, R, R+, W, L, N, and how many under no condition**.
"None of these" is the important row: every site in it is read by a person, and becomes a new condition or a reason.

### 9.1 Filled by S0 (2026-12-06)

Measured with the checker, not text: the spike's `ground` matched site by site with the analyzer's own edges (`sweep-w1`, layer off),
non-test files under the analysis root. The whole method, and every number below, is in
[`languages/typescript/engine/15-stubs.md`](../../../languages/typescript/engine/15-stubs.md). **The analyzer's open sites** (unresolved
`function_typed_value`): T3's server 6,246, V-NOC 473; library-made leaves (D56): 5,245 and 619. "Ends at a def" is the plan author's
rule of §1: only a site whose value ends at a def can become an edge. The sizes in §2–§8 above stay text sizes; these replace them
where they differ.

**T3's server** (with `@types/node`; 17,736 spike-open sites under `apps/server`; 5,431 more in workspace packages the analyzer does not sweep):

| Spike origin | Sites | Analyzer today | Condition | Ends at a def | Difference, and why |
|---|---|---|---|---|---|
| wrapped | 4,418 | 4,266 library-made `Effect.fn()()`, 152 external | C2 (D) | 4,266 (the holders are W1 defs) | 152: holders in packages outside the root |
| key-read | 3,140 (3,707 with the packages) | 2,884 open, 256 external | C11 (R+, S4) | 1,277 of 3,707 | 989 written in place (Q-ST5), 549 not followed (TC6, S3), 345 mixed, 407 other |
| lib-result | 1,174 | 968 library-made, 76 open, 62 any | C5, C6, C8 (R+, S3) | 0 on the 5 tried of each row | C8 needs the chain word (C9); values are data |
| project-result | 548 | 206 open, 167 any, 144 external | L (TC6) | not measured | |
| parameter | 1,451 | 864 open, 396 any, 151 external | not a stubs case: a parameter nobody passed stays open (D60) | — | |
| this | 16 | 9 open, 7 any | L (TC5) | — | |
| import | 1,651 | 237 resolved, 1,272 external (project code outside the root), 140 open | 1,790 `new` of a class with a library base (resolved); 294 imported holders (C2, W2) | — | |
| other | 5,338 | 1,776 resolved, 1,792 open, 1,569 any | resolved constructs 2,035; `sql` of a library service 1,403 (N, D16); the rest by §9.2 | — | |
| **total** | **17,736** | **2,013 resolved, 5,239 library-made, 2,180 external, 5,971 open, 2,202 any, 131 other** | | | |
| the checkout's gap (outside the percentages) | 1,460 | unresolved module aliases: `@effect/vitest` 1,140, `effect-acp/errors` 81, `@opencode/client/effect` 65, `unified` 40, … | C24 for this checkout only | — | |

**V-NOC** (1,230 spike-open sites, all under the root):

| Spike origin | Sites | Analyzer today | Condition | Ends at a def | Difference, and why |
|---|---|---|---|---|---|
| wrapped | 128 | 93 open, 29 library-made, 6 any | C1 (D) 93; C3 (R) 29 | 93; memo/forwardRef 5 of 5 tried | |
| lib-result | 639 | 586 library-made, 53 open | C15 zustand (323 in all), C21 `useState` setters 246 (D56: a library leaf, nothing for a stub to add) | 0 (C15: store actions are not defs, Q-ST5) | |
| project-result | 40 | 35 open, 4 library-made, 1 any | L (TC6) | not measured | |
| parameter | 312 | 201 open, 107 external (library-typed parameters), 3 any, 1 none | not a stubs case (D60) | — | |
| this | 7 | 7 open | L (TC5) | — | |
| import | 48 | 43 resolved, 5 open | — | — | |
| other | 56 | 23 open, 21 no edge (`import(…)`, C23), 6 resolved, 6 any | C23 21 | — | |
| key-read | 0 | | | | |
| **total** | **1,230** | **49 resolved, 619 library-made, 107 external, 417 open, 16 any, 22 none** | | | |

### 9.2 What no condition names

Twenty sites of T3's residual `other` (every 87th of 1,741), read: 9 are the layer's own work (an alias, a member read, a conditional
of project functions), 5 a bundled-library method on a value of union type, 2 the value of a project program (TC6, S3), 2 the
checkout's gap, 1 a call result the spike did not class, 1 an already resolved construct. No new condition.

Next: [03 the design](03-the-design.md)
