# 03.13.8 Step W1: the outline names a wrapped function

```
W1  (typescript-syntax, one field in core)
├── 1. what must be decided first
├── 2. the rule, written as it goes into qualnames.md
├── 3. where the code changes ──────── four places, by function name
├── 4. the fact on the def ─────────── core, and Python
├── 5. the fixtures ────────────────── one line per case, named and not named
├── 6. the proof ───────────────────── four checks, in order
├── 7. the measure ─────────────────── what to record, before and after
└── 8. stop and ask
```

**W1 is never merged alone.** The analysis crate reads this outline: the moment a wrapped function is a def, the walk of the def
around it stops at it ([09](09-w1b-ownership.md) §1), and its calls are in no tree until W1b draws the hand-over. W1 and W1b are one
branch and one tag, built in the order of [09](09-w1b-ownership.md) §8, which keeps every commit green.

## 1. What must be decided first

| Question | This file assumes | The owner's answer, 2026-12-04 |
|---|---|---|
| Q-WF1: is a function held through a wrapping call a def? | yes | yes (D76) |
| Q-WF2: which filter? | N2 with (d): §2 | as planned (D76) |
| Q-WF3: the field in core | yes, as a list: §4 | yes (D76) |
| Q-WF4: names inside | S1: nothing existing is renamed | **S2: a scope opens (D79). §2 "Names" and "The parent stays too" are superseded; the design of the rename is not written yet** |
| Q-WF7: filter (c) makes "is a def" depend on the body | keep (c) | keep (c), **and a holder with a marker is a def without (c)** (D78) |
| `useMemo` and other named computations | a def | a def; V-NOC may hide it by `wrappers` (D77) |

If an answer differs, this file changes before the coder starts. Two answers differ (D78, D79): §2 and §5 change before commit 4's prompt.
Commits 1 to 3 of [09](09-w1b-ownership.md) §8 do not depend on them.

## 2. The rule

The text below is what `languages/typescript/docs/qualnames.md` gains, in its table "What is a def", **before** any code (the snapshot
suite reads the fixtures, and the policy test reads the row `def`).

> **A function written inside the call that a name holds.** `const record = Effect.fn("x")(function* (e) { … })`,
> `const Fwd = forwardRef((props, ref) => …)`, `handle = useCallback(() => { … }, [])` in a class. The def is named by the holder,
> its kind is Function (Method for a class property or a property of a `const` literal), its range is the holder's statement, and its
> body is the function.

Two questions, answered apart (D79, from the S2 design of 2026-12-04): **does the holder open a scope**, and **is its function a def**.
The holder has the **wrapping shape** when the rows "holder" to "(b)" below hold; the shape alone opens a `.<locals>.` scope named by
the holder. Its function is a **def** when the shape holds and, in addition, (c) holds **or the holder carries a marker** (D78). So an
edit that adds or removes the only call in a body adds or removes a def, and never renames what is inside.

| | Condition | In code terms |
|---|---|---|
| holder | a `const` with a plain identifier name, a class property with a plain identifier name, or a property of an object literal that has a scope (the D21 holders) | the same three places that name a held arrow today |
| call | the holder's value **is** a call. Not under `await` or `yield`, not under parentheses, `as` or `satisfies` | the initializer's kind is a call |
| spine | from that call, going down: a call of a call's result (`f(a)(b)`), or a method called on a call's result (`f(a).pipe(b)`). The spine ends at a name (`Effect.fn`, `useCallback`) | |
| one function | among the arguments of the calls on the spine there is **exactly one** arrow or function expression without a name | two functions name nothing |
| (d) first | that function is the **first** argument of its call | `Effect.forEach(items, f)` names nothing |
| (b) a chosen callee | the first identifier of the spine's last callee (`Effect` in `Effect.fn`, `React` in `React.forwardRef`) is bound at the top level of the file: by an `import`, or by a function, class, enum, namespace or variable declared there (a destructured name counts) | `runs.filter(…)` inside a function, `this.x(…)`, `setTimeout(…)` name nothing |
| (c) it does something (decides the def, not the scope) | the function's body contains a call, a `new`, a JSX element, a tagged template, an `await` or a `yield`, **nested functions included** (as the measure, `rule.cjs`, counted). Or, instead of (c): the holder's JSDoc block carries a marker of the outline's `MarkerStyle` (D78) | `useStore((s) => s.tasks)` is not a def, and its holder still opens a scope |

What it is **not**, and stays so: a named function expression in the same place (`memo(function Memo() {})` is the def `Memo` already,
by its own name); a class expression; `let` and `var`.

**Names (S2, D79).** The def's qualname is made as for any def at that place: `record` at the top of a file, `Panel.<locals>.onSave`
inside the function `Panel`, `C.handle` in a class, `api.load` in a `const` literal. **A holder with the wrapping shape opens a
`.<locals>.` scope, whether or not its function is a def**: `const make = gen(function* () { const send = () => {…} })` names
`make.<locals>.send`; `const pick = useCallback(() => { const fmt = (x) => x; return fmt; }, [])` inside `Panel` names
`Panel.<locals>.pick.<locals>.fmt` although `pick` itself fails (c) and is not a def. A name in a qualname that is not a def has a
precedent: `api` in `api.load` (`enter_container`).

**D21's arrows open a scope too (D80).** An arrow or function held by a property of a `const` literal (`property_arrow`) is entered
like any function: `const api = { load: () => { function h() {} } }` names `api.load.<locals>.h` (it was `api.h`). With D79 and D80 every
function def opens a scope; the sentence of `qualnames.md` that lists what opens one gains "a holder of a wrapping call, whether or not
its function is a def".

**Parents.** A def's `parent` is the nearest enclosing frame that is a def: the wrapped def when its function is one, the D21 arrow,
and otherwise the def around (`pick` above is no def, so `fmt`'s parent is `Panel`).

**These rename existing defs**, on purpose (D79, D80; rule 10 amended by the owner). Counted by script: inside a wrapping shape 1,621
on T3 Code's server, 860 in its `packages/`, 24 on its web app, 16 on V-NOC, 25 on vscode (function defs only, [04](04-what-is-affected.md)
§1.1: the real count is somewhat higher, since every kind of def is renamed and the scope now comes from the shape); inside a D21 arrow
0, 6, 2, 0, 10 (every kind of def, any depth). Every rename is one that `former_names` (§4) predicts; any other is a stop.

**One consequence to know.** A new def, or a renamed one, can take a qualname that another def of the file already has. That def's
`occurrence` then moves. `former_names` gives the former list in source order, from which the former occurrence follows, so proof 3
sees it.

## 3. Where the code changes

All in `languages/typescript/crates/typescript-syntax/src/`.

| File, function | Change |
|---|---|
| `sem.rs` (the only module that may import tsrs) | `NodeKind` gains what the rule reads: a call, a property access, an import declaration, and the kinds filter (c) looks for. New readers: the arguments of a call, the callee of a call (`expression` may already give it), the names a file binds at its top level. No tsrs type leaves the module |
| `outline.rs`, new `fn wrapped(&self, init) -> Option<Wrapped>` | the whole rule of §2 in one place: answers when the shape holds, and returns the function's node, the callee text and whether (c) holds. Nothing else in the crate decides what "wrapped" means |
| `outline.rs`: `variable_statement`, `property`, `property_assignment` | each gets one arm, after the arm for a held arrow and before the fallback `self.visit(init)`: when `wrapped(init)` answers, open the holder's frame (below) |
| `outline.rs`, the holder's frame | `is_function: true`, named by the holder. When (c) holds or the holder has a marker: the def is pushed and the frame's `index` is it (as `enter` does). Otherwise `index: None` (as `enter_container` does): a scope with no def. Then the spine's other arguments and the function's body are walked inside the frame. `Entry.node` is the **function's** span, so the analysis finds the body |
| `outline.rs`, `property_arrow` (D80) | `enter` instead of `add`: the D21 arrow opens a frame |
| `outline.rs`, the marker for D78 | read in the walk, for a holder whose function fails (c), with the same reading `outline_with_nodes` uses after the walk (`marker::marker_of` on `p.above(range.start)`). So `walk` takes the `MarkerStyle`, and so do `has_def` and `starts_def`, which call it |
| `outline.rs`, the former names | each frame carries a second qualname, the one the rule before W1 gives: a wrapping-shape frame and a D21 frame add nothing to it (the old rule's `add` and "anonymous adds nothing"), and a def pushed under such a frame takes the former parent of the old rule. Computed in the same walk; `former_names` (§4) returns it |

> **🦀 Rust note: why `Option<Wrapped>` and not a `bool` plus lookups.** A function that returns `Option<T>` both answers "does it
> match?" and hands back what the match found, so the caller cannot use the pieces without having asked the question. A separate
> `is_wrapped()` and `wrapped_function()` could drift apart.

The top-level names (filter (b)) are collected **once per file**, before the walk, into the `Walker`.

## 4. The fact on the def

`core/analyzer-core/src/outline.rs`, on `Def`:

```rust
/// The calls this function is written inside, outermost first, as the text of each callee without its arguments:
/// `["Effect.fn"]`, `["forwardRef"]`; in Python the decorators, `["app.route", "login_required"]`. Empty for a plain def.
#[serde(skip_serializing_if = "Vec::is_empty")]
pub wrappers: Vec<String>,
```

- **A list, not one name**, because Python's shape is a list of decorators and rule 5 asks that core be shaped by two languages.
  TypeScript fills at most one entry at W1. ([05](05-the-options.md) §1.5 wrote `wrapped_by: Option<String>`; this replaces it.)
- **`skip_serializing_if`** keeps the JSON of every existing def byte for byte: an empty list is not written.
- `Def::new` starts it empty. `Def` is `#[non_exhaustive]`, so no other crate breaks.
- For `Effect.fn("x")(f)` the text is `Effect.fn`: the callee with every argument list removed.
- **Python** (`python-syntax`, a commit of its own, after W1): fills it from a def's decorators `[check: that the outline has the
  decorator list in hand]`. No Python name, range or test may move; the proof is the Python outline snapshots with only the new field
  added.

**The former names (D79), TypeScript only, not in core.** `typescript-syntax` exports:

```rust
/// For each def the naming rule before typescript-v0.5.0 also had (every def whose `wrappers` is empty), in the order of
/// `outline(text, …).defs`: what that rule called it. The renames of D79 and D80 are exactly the entries whose qualname or
/// parent differ from the outline's.
pub fn former_names(text: &str, dialect: Dialect, style: MarkerStyle<'_>) -> Vec<FormerName>;

#[non_exhaustive]
pub struct FormerName {
    /// Index into `outline(text, …).defs`.
    pub def: usize,
    pub qualname: String,
    /// Index into `outline(text, …).defs` of the def the old rule gave as parent.
    pub parent: Option<usize>,
}
```

- **Not a core field**: Python would never fill it, and rule 5 keeps one-language fields out of core.
- **Used as the proof's tool** (proof 3). The owner decided on 2026-12-04 that V-NOC does **not** migrate (early access: breaking a
  store of unmarked defs is accepted), so no driver change follows. It is a pure function of the text and costs nothing to keep;
  remove it when no proof needs it.
- `typescript-cli outline <file> --former` prints the old rule's outline in `outline`'s own format (the old defs only, with the former
  qualnames and parents), and `--renames` prints one line `former -> new` per renamed def.

## 5. The fixtures

`crates/typescript-syntax/tests/fixtures/`: `ts/wrapped.ts`, `tsx/wrapped.tsx`, `js/wrapped.js`. Write the expected outline by hand
first; bless only to compare.

| Case | Expected |
|---|---|
| `const a = wrap(() => { run(); })` with `wrap` imported | Function `a`, wrappers `wrap` |
| `const b = ns.fn("b")(function* () { yield* run(); })` | Function `b`, wrappers `ns.fn` |
| `const c = ns.gen(function* () { … }).pipe(ns.tag("c"))` | Function `c`, wrappers `ns.gen` |
| `const d = wrap(() => { run(); }, [dep])` (something after the function) | Function `d` |
| `const x = wrap(() => { const e = wrap(() => { run(); }); })`, and `const f = wrap(…)` inside a declared function `outer` | `x`, `x.<locals>.e` (parent `x`), `outer.<locals>.f` (parent `outer`) |
| a declared function and a held arrow **inside** a wrapped function `y` | `y.<locals>.inner`, `y.<locals>.arrow`, parent `y`; `--former` gives `inner`, `arrow` with the old parent (D79's rename) |
| `const pick = useCallback(() => { const fmt = (x) => x; return fmt; }, [])` inside `function Panel` (no call: (c) fails, no marker) | no def `pick`; `Panel.<locals>.pick.<locals>.fmt`, parent `Panel` (the scope comes from the shape) |
| the same `pick` with a marker in its JSDoc block (D78) | Function `Panel.<locals>.pick` with its marker; `fmt` named the same, parent `pick` |
| a marked `const sel = useCallback(() => item, [item])` (no call, marker present: the owner's fixture) | Function `sel` |
| `const api = { load: () => { function h() {} } }` (D21 arrow, D80) | `api.load`, `api.load.<locals>.h` (was `api.h`), parent `api.load` |
| a class property `handle = wrap(() => { run(); })` | Method `C.handle` |
| `const api = { load: wrap(() => { run(); }) }` | Method `api.load` |
| `const g = wrap(function named() { run(); })` | Function `named`, as today; no `g` |
| `const h = match(() => a(), () => b())` | none |
| `const i = each(items, (x) => run(x))` (the function is not first) | none |
| `const j = await wrap(async () => { run(); })`, `const k = yield* wrap(…)` | none |
| `const z = wrap(() => { run(); }).length` (a property read after the call, not a call: spike A collected it, the rule does not) | none |
| `const l = (wrap(() => { run(); }))`, `… as T`, `… satisfies T` | none |
| `const m = rows.filter((r) => keep(r))` inside a function, `rows` a local | none |
| `const n = setTimeout(() => run(), 1)` (a global, not imported) | none |
| `const o = pick((s) => s.tasks)` (no call inside) | none |
| `let p = wrap(() => { run(); })`, `var q = …`, `const { r } = wrap(…)` | none |
| `const s = a.pipe(ns.map((x) => run(x)))` (the function is an argument of an argument) | none at W1. **Since D88 (W1c step 2, `18b4998`): Function `s`, wrappers `a.pipe, ns.map`**: a wrapper inside a wrapper |
| `.tsx`: `const Fwd = forwardRef((props, ref) => <div />)`, `const Page = lazy(() => import("./Page"))` | `Fwd`; `Page` (a def: `import(…)` is a call, said in the snapshot's comment) |
| `.js`: `const { wrap } = require("lib"); const t = wrap(() => { run(); })` | Function `t` |
| a marker in the JSDoc block above `const a = wrap(…)` | read as `a`'s marker; `plan_marker` on `a` writes it there |
| the file cut every 50 bytes (the shared runner) | no panic |
| every fixture of the suite, old and new | `former_names` gives the outline the code before W1 gives, def for def (a test against a kept copy of the old snapshots, or the old binary's output: the coder chooses one and says which) |

## 6. The proof

In order. Each is reported with its numbers.

1. **The crate's tests.** `cargo test -p typescript-syntax` green, and it still does not compile the type checker. The new snapshots are
   read line by line against the table of §5.
2. **Only D79's and D80's renames, on fixtures.** `git diff` on `tests/snapshots/` shows new defs, `wrappers` on them, and renames
   of defs inside a wrapping shape or a D21 arrow; each rename is read against §2.
3. **Only D79's and D80's renames, on real code** (Fable's form, 2026-12-04). For every file of T3 Code, the V-NOC frontend, vscode
   `src` and the compiler's `src`: the **old** binary's `outline` and the **new** binary's `outline --former` are byte for byte the
   same. That checks the rule and `former_names` in one run: every old def is still there, with the same kind, range and order, and
   every name and parent that moved is one the old rule explains. Reported apart, per codebase: the renamed defs (`outline --renames`),
   against the script's 1,621 · 860 · 24 · 16 · 25 plus 0 · 6 · 2 · 0 · 10 (expect somewhat more: the script counted function defs only),
   and the defs whose occurrence moved. The reviewer runs this (the coder cannot see V-NOC); the coder leaves the two binaries in the
   corpus folder's `bin`.
4. **The count agrees with the measure.** New defs per codebase against [07](07-w0-measure-and-spikes.md) §2.1 (3,142 · 620 · 176 · 494),
   and the first twenty callees. A difference over a few percent is explained case by case: the script and the outline are two
   programs.

## 7. The measure

Recorded in `languages/typescript/engine/14-wrapped.md`:

| What | Where |
|---|---|
| defs per codebase, before and after | proof 3's two runs |
| renamed defs, and defs whose occurrence moved | proof 3 |
| time to outline every file of vscode `src`, before and after (the fast crate must stay fast: the rule adds one pass over the top-level statements and a walk of each candidate's body) | three runs each, the median |

## 8. Stop and ask

- Proof 3's two outputs differ anywhere: an old def is missing, or its range, kind, order, name or parent moved in a way the old
  rule does not explain.
- The renamed defs are far above the counts of §2 and the reason is the rule, not the script.
- The count is far from the measure and the reason is the rule, not the script.
- `sem.rs` cannot give a reader the rule needs without a tsrs type leaving the module.

Next: [09 step W1b, ownership](09-w1b-ownership.md)
