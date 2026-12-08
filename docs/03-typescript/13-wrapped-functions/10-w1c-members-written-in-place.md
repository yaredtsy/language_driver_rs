# 03.13.10 Step W1c: a member written in place

```
W1c  (typescript-syntax; the analysis follows by rules it already has)
├── 1. what is missing ─────────────── one real file, and the same member written three ways
├── 2. what the analyzer does today ── probed: a method in the same place is already a def
├── 3. the measure ─────────────────── where such functions sit, on five codebases
├── 4. the choices ─────────────────── five rules with their numbers, and the one I recommend
├── 5. the rule ────────────────────── as it would go into qualnames.md
├── 6. names ───────────────────────── no new naming rule; scopes, renames, shared names
├── 7. a wrapper inside a wrapper ──── the name of a store, and why it is decided now
├── 8. what changes in the trees
├── 9. what it gives, and what it does not
├── 10. where the code changes
├── 11. fixtures and policy rows
├── 12. the proof
├── 13. the steps, and the order with the tag
├── 14. the decisions that are yours
└── 15. what I did not check
```

**Decided on 2026-12-07: D87 (Q-WF8 = C), D88 (Q-WF9 = yes), D86 (Q-WF10 = yes); nothing is built.** This file answers Q-ST5 of the stubs plan
([`14-stubs/11`](../14-stubs/11-steps-and-decisions.md) §3), which is a question about names and so belongs to this folder. It reopens
one part of D21 (2), the owner's pin of 2026-11-12, so every rule below waits for the owner's answer (§14). Written 2026-12-06.

## 1. What is missing

```ts
// T3 Code, apps/server/src/workspace/LayoutCommandApprovals.ts
const make = Effect.gen(function* () {
  …
  return LayoutCommandApprovals.of({
    isApproved: Effect.fn("LayoutCommandApprovals.isApproved")(function* (input) { … }),
  });
});
```

`isApproved` is a function with a name, written by a person, called from other files as `approvals.isApproved(…)`. The outline has
`make` and not `isApproved`. One function, written three ways:

| Written as | Today |
|---|---|
| `const isApproved = Effect.fn("x")(function* (input) { … }); return Svc.of({ isApproved });` | a def (D76, W1) |
| `return Svc.of({ isApproved(input) { … } })` (a method) | a def, `make.<locals>.isApproved` (since the first tag) |
| `return Svc.of({ isApproved: Effect.fn("x")(function* (input) { … }) })` | **not a def** (D21 (2)) |
| `return { load: () => { … } }`, `create((set) => ({ load: () => { … } }))` | **not a def** (D21 (2)) |

A stub adds an edge and never a def ([`14-stubs/02`](../14-stubs/02-the-conditions.md) §1). So no later step can draw a call to the
last two: not S4 (services), not a zustand row. The stubs plan measured what that costs: 989 of the 3,707 calls of a service member on
T3's server end at such a function ([`14-stubs/09`](../14-stubs/09-s4-keys-and-services.md) §2a), and every store action of V-NOC is one.

## 2. What the analyzer does today

Probed on 2026-12-06 with the built CLI (`cli-w1-4a`, W1's code) on a scratch file, kept with the hand-off notes
(`wrapped-functions/qst5-out/probe-methods`).

| The code | Outline | Tree |
|---|---|---|
| `function makeM() { return { load() { f(); }, nested: { deep() { g(); } } }; }` | `makeM.<locals>.load`, `makeM.<locals>.nested.deep` | `makeM` → `load [Passed]` → `f` |
| `function makeA() { return { load: () => { f(); } }; }` | only `makeA` | `makeA` → `f` |
| `makeM().load()` and `makeA().load()` in a caller | | the first reaches the def `load`; the second is unresolved, `function_typed_value` |
| `run({ onDone() { f(); } })` inside `useM` | `useM.<locals>.onDone` | `useM` → `onDone [Passed]` → `f` |
| `return of({ load() { f(); } })` inside `makeOf` | `makeOf.<locals>.load` | passed; `makeOf().load()` reaches it |
| `const useStore = wrap((set) => ({ inc() { f(); } }))` | `useStore.<locals>.inc` | `useStore` → `inc [Passed]` → `f` |
| at the top of a file: `const A = of({ load() {} }); const B = of({ load() {} });` | `load` and `load` (one qualname, twice) | `A.load()` reaches the first |

So for a **method**, everything is already there, in every position: a name, an owner for its calls, the passed edge from the def
around it, and a call that the engine resolves to it. The whole question is whether `key: function` is treated as `key() {}` is, and
where. Nothing new has to be invented for names or for edges.

> **Why the two were split.** The engine's own rule (the editor's call hierarchy) names a method and does not name a property that
> holds an arrow. D21 added the arrow where the name is stable, under a `const`, and nowhere else. The fear was right for one group,
> as §3 shows: an object passed to a library is mostly a bag of callbacks.

## 3. The measure

By a throwaway script over the syntax, as the outline works (`wrapped-functions/scripts/qst5.cjs`, the TypeScript parser; files that
are not tests). A **candidate** is a property of an object literal that no `const` holds, with an identifier or string key, whose
value is an arrow or an anonymous function expression, or a call with D76's wrapping shape. "Does something" is D78's filter (c).
It is a second program, not the outline: expect the built rule to differ by a few percent, as W1's did.

| | T3 server | T3 packages | T3 web | V-NOC | vscode |
|---|---|---|---|---|---|
| files | 888 | 922 | 1,558 | 383 | 8,126 |
| candidates | 2,156 | 2,619 | 1,429 | 211 | 7,668 |
| that do something | 1,815 | 1,762 | 1,197 | 202 | 6,191 |

**By what holds the function and where the literal sits** (those that do something):

| Group | Example | T3 server | T3 packages | T3 web | V-NOC | vscode |
|---|---|---|---|---|---|---|
| **R1** the value is a wrapping call, any literal | `run: Effect.fn("x")(function* () {…})` | 523 | 387 | 46 | 0 | 111 |
| **R2** an arrow, in a literal a function gives back | `return { load: () => {…} }`, `(set) => ({ load: () => {…} })` | 210 | 288 | 430 | 97 | 1,163 |
| **R3** an arrow, in the argument of a call that is given back | `return Svc.of({ load: () => {…} })`, `return useMutation({ mutationFn: () => … })` | 255 | 233 | 107 | 77 | 259 |
| the rest: an arrow in any other argument, an array, a branch | `Effect.catchTags({ NotFound: (e) => … })`, `run({ onDone: () => … })` | 827 | 854 | 614 | 28 | 4,658 |

What each group is, read from its largest callees and files:

- **R1 is service members.** On T3's server the wrappers are `Effect.fn` 388, `Effect.fnUntraced` 61, `Effect.gen` 17. V-NOC has none.
- **R2 is stores and factories.** Of V-NOC's 97, 84 are in its zustand stores and slices; the other 13 are hooks that give back an
  object, and dialog items. T3's web app: `composerDraftStore`
  59, `rightPanelStore` 43. vscode: `dispose` 256, `run` 89 (`return { dispose: () => … }`).
- **R3 is mixed, and syntax cannot split it.** On V-NOC 76 of 77 are `useMutation` (60) and `useQuery` (16) options. On T3's server the
  largest are `Effect.tryPromise` 72, `Option.match` 69, `Effect.try` 46: members named `try`, `catch`, `onSome`. The service shape
  `return Svc.of({ load: () => … })` is in the same group, and to the outline `Svc.of(…)` and `useMutation(…)` are the same thing.
- **The rest is callbacks**: `Effect.catchTags` 230, `Option.match`, `Effect.tryPromise` in other positions.

**Names that would be shared** (two new defs with one scope and one key, so one qualname with `occurrence` 1 and 2):

| | T3 server | T3 packages | T3 web | V-NOC | vscode |
|---|---|---|---|---|---|
| R1 and R2 | 18 | 7 | 3 | 0 | 23 |
| every candidate | 174 | 291 | 110 | 5 | 1,101 |

A qualname that depends on `occurrence` moves when someone adds another `Effect.tryPromise` above it. That is the unstable name D21
kept out, and here it has a size.

**Which positions the service calls need.** The 989 calls of §1, joined to this script's rows by file and member name (922 joined):

| The member is | Sites | In group |
|---|---|---|
| a wrapping call in `return Svc.of({…})` | 600 | R1 |
| a wrapping call elsewhere (a returned literal 21, a call a name holds 18, other 3) | 42 | R1 |
| a wrapping call, not joined (the bind is in another file than the script's row) | 67 | R1 |
| an arrow in a returned literal | 173 | R2 |
| an arrow in `return Svc.of({…})` | 107 | R3 |

## 4. The choices

| | Rule | New defs: T3 server · packages · web · V-NOC · vscode | Of the 989 service calls | Cost |
|---|---|---|---|---|
| A | nothing changes | 0 | 0 | S4 stops at 34% of T3's service calls; no store action is ever a node |
| B | R1 | 523 · 387 · 46 · 0 · 111 | 631 to 698 | none seen: every one is a function its author wrapped by hand |
| **C** | **R1 and R2** | **733 · 675 · 476 · 97 · 1,274** | **804 to 871 (81% to 88%)** | 51 shared names in all five; V-NOC's store actions become nodes |
| D | C and R3 | 988 · 908 · 583 · 174 · 1,533 | 911 to 978 | every `useMutation` and `useQuery` option on V-NOC, every `try` / `catch` of `Effect.tryPromise` |
| E | every literal | 1,815 · 1,762 · 1,197 · 202 · 6,191 | as D | 1,681 shared names; each callback a node |

(The low end of a range counts the joined sites that do something; the high end adds the 67 not joined.)

**I recommend C.** B and C are both "a function someone gave a name and a home"; D and E add what a library calls back, which is
what `Calls inside an anonymous function belong to the enclosing def` exists for. C is the smallest rule that names V-NOC's own
stores. What C leaves out is counted: 107 service calls whose member is a plain arrow inside `Svc.of({…})`. They stay unresolved
with the reason `anonymous_function_called`, and the person can wrap the member or return the literal.

With C, S4's floor on T3's server goes from 1,277 to at least 2,081 of 3,707 calls (56%), before TC6 and S3 follow the 894 that pass
through a value.

## 5. The rule

What `languages/typescript/docs/qualnames.md` would gain, in "What is a def", **before** any code. It widens two existing rows; it
adds no kind and no naming rule.

> **A function held by a property of an object literal** is a def in two more places than D21's `const` literal:
>
> 1. **wrapped, in any object literal**: the property's value has D76's wrapping shape (a call; one anonymous function on its spine,
>    the first argument of its call; the last callee's first name bound at the top of the file).
>    `return Svc.of({ run: Effect.fn("x")(function* () { … }) })`.
> 2. **an arrow or an anonymous function expression, in a literal that a function gives back**: the outermost literal (going out
>    through property values of literals, as D21 (1)(b)) is the operand of `return`, or the body of an arrow written without braces,
>    directly or through `as`, `satisfies` or parentheses. `return { load: () => { … } }`, `(set) => ({ load: () => { … } })`.
>
> In both: the key is an identifier or a string literal; the function is a def when its body does something (filter (c)) or the
> property's JSDoc block carries a marker (D78); the property opens a scope whether or not its function is a def (D79). Kind Method;
> range the property, key to end of value; the marker is a JSDoc block above the property (as D21). `wrappers` as D76 for (1), empty
> for (2). **The name is the one a method written in the same place has.**

Stays not a def: an arrow in a literal that is an argument (`run({ onDone: () => … })`, `return useMutation({ mutationFn: () => … })`,
`return Svc.of({ load: () => … })`), an array element, a branch of a conditional, a spread, a class property's value, `let` and
`var`, `export default { … }`; a computed or numeric key; a shorthand property (`{ record }` names an existing def: D22).

## 6. Names

**No new naming rule.** §2 shows what a method is called in each of these places, and those names are frozen and pinned by
snapshots. A property that holds a function takes the same name: the scope around it, the keys of the literals it is nested in, its
key. `make.<locals>.isApproved`, `createFocusSlice.<locals>.focusNode`, `makeM.<locals>.nested.deep`.

Three things follow, each with its count (script, R1 and R2, the five codebases in the order of §3):

| | Count | What happens |
|---|---|---|
| **The new def opens a scope**, as every function def does since D79 and D80. A def written inside it gains its name in front: `return { load: () => { function h() {} } }` names `make.<locals>.load.<locals>.h` (it was `make.<locals>.h`) | 41 · 152 · 12 · 0 · 15 existing defs renamed (approximate: the script's list of what is a def is shorter than the outline's) | a rename, so rule 10 needs the owner's decision row. `former_names` gives the former name: under the former rule these properties add nothing |
| **Under an unnamed function the name comes from what is around that function.** `export const layer = Layer.effect(Svc, Effect.gen(function* () { return { get: () => … } }))` names `get`, at the top of the file | 119 · 51 · 220 · 55 · 164 new defs sit under an unnamed function; 36 · 4 · 8 · 0 · 14 are wrapped members with no function around at all | as a method there is named today. §7 is about the largest group of these |
| **Two members can share a qualname** | 18 · 7 · 3 · 0 · 23 | `occurrence` 1 and 2, as two methods there do today. A new def written **before** an existing def of the same qualname moves that def's `occurrence`: the proof lists each (§12) |

## 7. A wrapper inside a wrapper

V-NOC's stores are written with middleware:

```ts
const useTabStore = create<TabStore>()(devtools(immer((set, get) => ({ openTab: (id) => { … }, … }))));
```

D76's shape wants the function to be a **direct** argument of a call on the spine. Here it is inside `immer(…)` inside `devtools(…)`,
so `useTabStore` is not a wrapped def and opens no scope. With §5 alone, `openTab` is a def named **`openTab`**, at the top of the
file, handed over by the file's own code. 51 of V-NOC's 97 new defs are in this state (eight of its nine stores with middleware).

The same shape is React's `memo(forwardRef((props, ref) => …))`, and Python's two decorators on one function. `Def.wrappers` is
already a list, outermost first.

**Nested rule, tried by script** (`scripts/nested.cjs`): on the spine, exactly one argument carries the function; it is the first
argument of its call; it is the function, or a call for which the same holds; every callee's first name is bound at the top of the
file. Holders (a `const` or a class property) that have the shape only with nesting, and do something:

| | T3 server | T3 packages | T3 web | V-NOC | vscode |
|---|---|---|---|---|---|
| wrapping shape today | 3,095 | 1,582 | 940 | 443 | 584 |
| only with nesting | 108 | 41 | 21 | 9 | 3 |
| existing defs inside them (renamed) | 17 | 1 | 5 | 16 | 0 |
| largest chains | `Layer.unwrap` > `Effect.gen` 17, `Layer.effectDiscard` > `Effect.gen` 15 | `Effect.scoped` > `Effect.gen` 5 | `create` > `persist` 8 | `create` > `devtools` 6, `create` > `devtools` > `immer` 3 | |

With it, `useTabStore` is a def (`wrappers: create, devtools, immer`) and its action is `useTabStore.<locals>.openTab`: the store is
a node and its actions are under it.

**Why it is asked now.** D76 says widening the wrapping shape later is free. That was true before D79. Now a wrapping shape opens a
scope, so widening it later **renames** what is inside: the 16 defs above on V-NOC, and every store action §5 would have named
`openTab`. Before `typescript-v0.5.0` is tagged it costs nothing; after, it is a second rename release. So the two are decided
together, and built as two commits.

## 8. What changes in the trees

All by rules the analysis has today (§2 shows them at work for a method). Each is a `[check]` for the coder, not a new rule.

| | Before | After |
|---|---|---|
| the calls written inside the member | sites of the def around it | sites of the member |
| the def around it | draws those calls as its own | draws one node, the member, `[Passed]`, with the calls under it. For (1) by W1b's rule (`Def.wrappers` is not empty, [09](09-w1b-ownership.md) §2.1); for (2) by the rule that hands over a method written in an expression (D22 step 4) |
| a call the engine resolves to the property: `makeA().load()`, a factory with an inferred type | unresolved, `function_typed_value` | the def, **at every precision** (D21 (6): the checker's declaration is the property, and it maps to a def when the outline has one). The default trees change |
| a call through a declared type: `approvals.isApproved(…)`, `useTabStore((s) => s.openTab)` | unresolved | **unchanged by this step**: the declaration is the interface's member. That edge is S4's, or a zustand row's |
| the object as a value in the context layer | the member is an anonymous function | the member is a def: what S4 needs at the end of a key read |

## 9. What it gives, and what it does not

| | Gives | Does not give |
|---|---|---|
| T3's server | 733 functions become nodes with their own calls; S4 can end at them: 804 to 871 of the 989 calls | 107 calls whose member is a plain arrow in `Svc.of({…})`; the edge itself (S4, after TC6 and S3) |
| V-NOC | 97 store actions and hook members become nodes, each a place for a doc; their calls leave the store's flat list. With §7, nine stores become nodes | **the call from a component to an action.** `useTabStore((s) => s.openTab)` needs the zustand row, S3, and a way to say the store's two call forms ([`14-stubs/03`](../14-stubs/03-the-design.md) §2.4). `useMutation` options stay as they are (C16) |
| every project | a factory's members are reached where the engine sees them (§8 row 3) | |

## 10. Where the code changes

In `languages/typescript/crates/typescript-syntax/src/`, the places W1 touched ([08](08-w1-the-outline.md) §3).

| File, function | Change |
|---|---|
| `outline.rs`, **one function that says which property holds a def** | today the `const`-literal arm decides for D21 and D76. The new function answers for all three (a `const` literal; wrapped in any literal; an arrow in a returned literal) and returns what was matched. No second place asks "is this literal returned" |
| `outline.rs`, the walk of an object literal | carries one fact down: is this literal given back (the operand of `return` or an arrow's body, or a property value of such a literal). `[check]` whether `sem.rs` has the readers (a `return`'s operand, an arrow's body without braces) |
| `outline.rs`, the holder's frame | as W1's: `is_function: true`, named by the key; a def when (c) or a marker, else a scope with no def |
| `outline.rs`, `wrapped` (only if §7 is yes) | an argument that is itself a wrapping call carries the function; `wrappers` lists every callee, outermost first |
| `outline.rs`, the former names | the new frames, and the nested shape's frames, add nothing under the former rule |

In `typescript-analysis`: nothing is expected to change in `src/`. `[check]`, each with a fixture before it is trusted: the hand-over
of §8 row 2 for a property that holds an arrow; `def_of` for the property (D21 (6)); the tripwire reads the property's type for such
a def (as W2 §4 says for a holder). If one fails, the fix is in the arm that already serves the method, not a new arm.

Core, Python, Rust, Bend: no change.

**The three `[check]`s, answered by reading the code at `cb92c52` (2026-12-07, step 0; not run: each has its fixture in §11).**

1. **The readers in `typescript-syntax/src/sem.rs`.** A `return` has no `NodeKind` today: `Kind::ReturnStatement` falls into `Other`, and the
   walk reaches its literal only through `children`. tsrs's `Node::expression()` does read a return's operand (`Option`, `None` for a bare
   `return;`), **but it panics on a kind it does not handle**, and `Parsed::expression` calls it unguarded. So step 1 adds
   `NodeKind::ReturnStatement` to `map_kind` and asks `expression` only after the kind says so. An arrow's body needs nothing new: `body()`
   gives the expression of a body without braces, a braced body is a block (`Other`), and `Walker::unwrapped` already sees through
   parentheses, `as`, `satisfies` and `<T>`, so "unwrapped body is an `ObjectLiteral`" is the test. "Given back" is a fact the walk carries
   down from those two places through property values of literals; nothing else in the outline asks it.
2. **The hand-over of a property that holds an arrow.** Already there, by the rule that serves a method: `sem/collect.rs` pushes every
   literal for which `literal_is_handed` holds, and `handed_position(…, creating = true)` answers `true` for the operand of `return`, for an
   arrow's body (through parentheses) and for an argument; `Sem::functions_of_literal` (`sem/handed.rs`) then takes each property whose
   unwrapped value is in `def_of`, at its key, through nested literals. So an arrow def of §5 (2) is handed over at its key as soon as the
   outline names it, with the key's text on the edge. A wrapped member of §5 (1) is handed over by W1b's rule (`body.nested`, `wrappers` not
   empty, at the holder's `name_range`, which is the key): the literal path finds nothing for it (its value is a call, not in `def_of`), so
   there is one edge, not two.
3. **`def_of` and the tripwire.** `sem/hierarchy.rs` `callable_declarations` already maps **any** `PropertyAssignment` whose initializer is
   a function value to that initializer (the D21 addition does not ask for a `const`), so `makeA().load()` reaches the new def at both
   precisions once `def_of` has the arrow (row `member-call`). For a **wrapped** member (§5 (1)) the property's initializer is a call, so a
   call of `x.run()` is unchanged by W1c: it is W2's, as row `wrapped-call` says for a holder; §8 row 3 is about arrows only. The
   tripwire (`sem/resolve.rs` `Sem::fits`) takes the type of the symbol of the def's node: for an arrow member that is the arrow's own type,
   as for a D21 arrow, so it fits. For a wrapped member it would be the generator's type, the case of [`14-stubs/07`](../14-stubs/07-w2-links-by-name.md)
   §4; W1c draws no wrapped member through a value (the layer reads the property's value as a call), so it does not meet it before W2.

## 11. Fixtures and policy rows

Outline fixtures (one line per case in `typescript-syntax`, named and not named):

| Case | Expect |
|---|---|
| `return of({ run: wrap(function* () { a(); }) })` inside `make` | `make.<locals>.run`, Method, `wrappers: wrap` |
| `return { load: () => { a(); } }`; `(set) => ({ load: () => { a(); } })`; through `as` and `satisfies`; a nested literal | defs, named as §6 |
| `return { get: () => x }` (does nothing); the same with a marker above the property | no def, but a scope; a def (D78) |
| `run({ onDone: () => { a(); } })`, `return use({ fn: () => { a(); } })`, `[{ run: () => a() }]`, `c ? { f: () => a() } : d` | not defs |
| `return { load: () => { function h() {} } }` | `….load.<locals>.h`; `--former` gives the old name |
| two literals with one key in one function; a new def before an existing def of the same qualname | `occurrence` 1 and 2; the existing def's move is listed |
| a member under an unnamed function at the top of a file | the bare key |
| (§7) `const s = make()(mw(inner((set) => ({ inc: () => { a(); } }))))`; `const C = memo(fwd((p, r) => { a(); }))` | `s`, `wrappers: make, mw, inner`; `s.<locals>.inc`; `C` with two wrappers |

Policy rows (`languages/typescript/docs/policy.md`, written before the coder blesses them). **Written on 2026-12-07** (step 0): `member-wrapped`, `member-returned`, `member-argument`, `member-declared-type` in the table, `member-call` as a context row (its two halves are the two precisions). `member-store` goes into `policy.md` with step 2's prompt (the policy test fails on a row whose fixture is not there yet); its expected text is below. The table as Fable proposed it:

| Row | Shows |
|---|---|
| `member-wrapped` | the tree of `make`: `run [Passed]`, and `a` under it |
| `member-returned` | the same for an arrow in a returned literal |
| `member-argument` | an arrow in an argument literal: `a` stays under the def around it. The row that pins what C leaves out |
| `member-call` | `make().load()` reaches the def, with and without `--engine-only` |
| `member-declared-type` | a call through an interface's member stays unresolved: this step does not claim it |
| `member-store` (context) | a store's action is a def and is handed over; the selector call stays a library leaf |

**The expected snapshots, written by hand** (step 0, from the rule and today's output of the same files with `cli-w1-4a`; the probe
files are the fixtures below). The coder writes these files, runs, and **reports any line that differs before blessing**. The spelling of an
`External` or of a callee text is the existing rule's; a difference there is reported, not a stop. Any other difference is a stop.

The fake library for `member-store` (`node_modules/storekit/index.d.ts`, with a `package.json` as `wrapkit`'s):

```ts
export declare function create<S>(): (init: (set: (patch: Partial<S>) => void) => S) => <U>(select: (state: S) => U) => U;
export declare function mw<T>(f: T): T;
export declare function inner<T>(f: T): T;
```

`policy/member-wrapped.txt`, from `src/member_wrapped.ts` (`make() { return Analytics.of({ run: fn("run")(function* (e: string) { send(e); }) }); }`):

```
== make
make
  make.<locals>.run [Passed]
    send
edges:
make | Analytics.of | external wrapkit of
make | run | pass make.<locals>.run
make | fn | external wrapkit fn
make | fn("run") | unresolved no_declaration
make.<locals>.run | send | call send
== make.<locals>.run
make.<locals>.run
  send
edges:
make.<locals>.run | send | call send
```

`policy/member-returned.txt`:

```
== make
make
  make.<locals>.load [Passed]
    a
  make.<locals>.nested.deep [Passed]
    b
edges:
make | load | pass make.<locals>.load
make | deep | pass make.<locals>.nested.deep
make.<locals>.load | a | call a
make.<locals>.nested.deep | b | call b
== makeSet
makeSet
  makeSet.<locals>.inc [Passed]
    a
edges:
makeSet | inc | pass makeSet.<locals>.inc
makeSet.<locals>.inc | a | call a
```

`policy/member-argument.txt` (the same before and after W1c):

```
== make
make
  a
  b
edges:
make | register | external wrapkit register
make | a | call a
make | Analytics.of | external wrapkit of
make | b | call b
```

`policy/member-declared-type.txt`:

```
== caller
caller
  makeL
    makeL.<locals>.load [Passed]
      a
edges:
caller | makeL | call makeL
caller | makeL().load | unresolved function_typed_value
makeL | load | pass makeL.<locals>.load
makeL.<locals>.load | a | call a
```

`context/member-call.txt` (project `fixtures/context/member-call`, `src/main.ts`; the "on" half is the same text):

```
== caller
-- off
caller
  makeA
    makeA.<locals>.load [Passed]
      a
  makeA.<locals>.load
    a
edges:
caller | makeA | call makeA
caller | makeA().load | call makeA.<locals>.load
makeA | load | pass makeA.<locals>.load
makeA.<locals>.load | a | call a
-- on
(as off)
```

`context/member-store.txt` (step 2; project `fixtures/context/member-store` with `storekit`; `src/main.ts`:
`export const useCount = create<Count>()(mw(inner((set) => ({ n: 0, inc: () => { save(1); } }))));` and
`export function Panel() { const inc = useCount((s) => s.inc); inc(); }`; entries `useCount`, `Panel`; both halves alike):

```
== useCount
-- off
useCount
  useCount.<locals>.inc [Passed]
    save
edges:
useCount | inc | pass useCount.<locals>.inc
useCount.<locals>.inc | save | call save
== Panel
-- off
Panel
edges:
Panel | useCount | external storekit create()()
Panel | inc | unresolved function_typed_value
```

`Panel`'s half is today's answer (probed): a call of the store is a library-made `External` (row `wrapped-call` until W2), and `inc()`
is a call's result. After step 1 alone, before step 2, the action is the def `inc` at the top of the file (the arrow around it is
anonymous); step 2 renames it `useCount.<locals>.inc`, and `--renames` lists it.

## 12. The proof

W1's and W1b's proofs, run again; each is reported with its numbers.

1. **The crates' tests**, and `typescript-syntax` still does not compile the type checker.
2. **Only the renames of §6 and §7.** For every file of T3 Code, V-NOC's frontend, vscode `src` and the compiler's `src`: the old
   binary's `outline` equals the new binary's `outline --former`, byte for byte ([08](08-w1-the-outline.md) §6, proof 3). The old
   binary is the one **before W1** (`cli-c-close`), so the release has one former rule. Reported per codebase: new defs against §3
   and §7; renamed defs; every existing def whose `occurrence` moved.
3. **Every new def is led to.** W1b's proof 2, with the new defs in it: the body a member is written in has a passed edge to it.
4. **No call lost**: `measure_coverage`, the same number of call-like nodes before and after, misses 0.
5. **Only the owner moved**: the edge dump (`TS_SWEEP_EDGES`) before and after. A site inside a new def has the same target and a new
   owner. A site whose target changed must be §8 row 3 (unresolved before, a new def after): listed and counted. Any other is a stop.
6. **Read by hand**: V-NOC's `TaskDetailPanel` (it reads three stores), the tree of one store file, T3's `LayoutCommandApprovals.ts`.
7. **Cost**: the outline of vscode `src`, three runs, the median; the cold request on V-NOC and on T3 with Effect linked (more defs
   are more contexts).

**Stop and ask** when: proof 2's two outputs differ; a new def has nothing that leads to it; the new defs are far from §3 and the
reason is the rule; an existing def's `occurrence` moves in a file of V-NOC.

## 13. The steps, and the order with the tag

| # | Do | Who | Proof |
|---|---|---|---|
| 0 | the answers of §14 as decision rows; the rows of §5 in `qualnames.md`; the three `[check]`s of §10 answered here | the owner, then the supervisor | the owner's words in the rows |
| 1 | the rule of §5, the former names, the outline fixtures, every moved snapshot listed with its reason | coder | 1, 2. **Done** `fbe0a07`, reviewed 2026-12-07 ([`engine/14-wrapped.md`](../../../languages/typescript/engine/14-wrapped.md)): 731 of the script's 733 on T3's server, 97 of 97 on V-NOC, former names equal everywhere |
| 2 | (if §7 is yes) the nested shape, as its own commit: it moves other snapshots | coder | 1, 2. **Done** `18b4998`, reviewed 2026-12-07 (`engine/14-wrapped.md`): V-NOC 9 of 9 stores, 67 renames all under them; T3 server 103 of 108 `const` holders |
| 3 | the policy rows and their fixtures; proof 3's test takes the new defs | coder | 1, 3. **Done**: rows with steps 1 and 2; test `ee5334d` (every def without a former name, 21 led to) |
| 4 | the proofs on real code, the measure | coder, and the supervisor for V-NOC | 4 to 7. **Done** 2026-12-07 (`engine/14-wrapped.md`): no call lost, only §8 row 3 changed target (13 · 948 · 1 on compiler, T3 server, V-NOC), cost flat |
| 5 | `qualnames.md` and `policy.md` as built, `engine/14-wrapped.md`, the tag notes (new defs, renames, the counts) | supervisor | reviewed |

**The order I propose** (yours to change):

```
W1c (this file) → W1 commit 5 (Python fills wrappers) → tag typescript-v0.5.0   one release that renames, with one former rule
→ S1 → S2 → W2 → tag                                                            stubs: the format, the matching, calls of wrapped names
→ TC6 → S3 → S4 → tag                                                           values through a library, then services
```

S1 changes no graph and no name, so it can be built while §14 waits for you; it conflicts with nothing here.

## 14. The decisions that are yours

| | Question | My answer | Blocks |
|---|---|---|---|
| **Q-WF8** (was Q-ST5; answered: **D87**, C) | Which functions held by a property of an object literal become defs, beyond D21's `const` literal: A none, B wrapped members, C wrapped members and arrows of a returned literal, D also arrows in the argument of a returned call, E every literal (§4)? With filter (c) and D78's marker, as for wrapped defs | **C** | this step; 27% of S4's ground on T3 |
| **Q-WF9** (answered: **D88**, yes) | Does a wrapper inside a wrapper name its function too (`create()(devtools(immer(fn)))`, `memo(forwardRef(fn))`), with the scope that follows (§7)? | **yes**, now: after the tag it is a rename. If no, a store action under middleware is named by its bare key, and a later yes renames it | step 2; the names of 51 of V-NOC's new defs |
| **Q-WF10** (answered: **D86**, yes) | Does `typescript-v0.5.0` wait for this step, so the release renames once? | **yes** | the tag |

Each answer amends a row that is yours: Q-WF8 amends D21 (2) for "a return value", Q-WF9 amends D76's shape, and both rename
existing defs under the amended rule 10 (the counts of §6 and §7 go into the tag notes).

## 15. What I did not check

- **Every count is the script's**, by syntax, with its own short list of what a def is and what opens a scope. The outline's numbers
  come with proof 2.
- **The hand-over of a property that holds an arrow** when its literal is returned or is an arrow's body. §2 ran it for a method.
- **How many sites turn from unresolved to a def by the engine alone** (§8 row 3). Proof 5 counts them.
- **The 67 service calls not joined** in §3: wrapped members; whether each does something is not known.
- **Q-WF9 and W2.** [`14-stubs/07`](../14-stubs/07-w2-links-by-name.md) §2 says "the wrapping call is the whole value" and asks one
  row. With two wrappers the rule must ask every wrapper on the way (`memo(forwardRef(f))`: both rows say the name is the function;
  `create()(devtools(f))`: `create()` does not, so a call of the store stays a leaf). Not designed.
- **The nested rule's odd catches**: `X.pipe(Schema.check(Schema.makeFilter(fn)))` is a chain the script names (a handful on T3).
- **V-NOC's side**: how its tree shows 97 new nodes, and whether it wants to hide some. A def of group (2) has no `wrappers` to hide by.
- **The tripwire** for a member def, and the cost of the added contexts.

Back: [the folder's README](README.md)
