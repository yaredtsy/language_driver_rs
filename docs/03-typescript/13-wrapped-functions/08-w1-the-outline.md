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

It is a def when **all** of these hold:

| | Condition | In code terms |
|---|---|---|
| holder | a `const` with a plain identifier name, a class property with a plain identifier name, or a property of an object literal that has a scope (the D21 holders) | the same three places that name a held arrow today |
| call | the holder's value **is** a call. Not under `await` or `yield`, not under parentheses, `as` or `satisfies` | the initializer's kind is a call |
| spine | from that call, going down: a call of a call's result (`f(a)(b)`), or a method called on a call's result (`f(a).pipe(b)`). The spine ends at a name (`Effect.fn`, `useCallback`) | |
| one function | among the arguments of the calls on the spine there is **exactly one** arrow or function expression without a name | two functions name nothing |
| (d) first | that function is the **first** argument of its call | `Effect.forEach(items, f)` names nothing |
| (b) a chosen callee | the first identifier of the spine's last callee (`Effect` in `Effect.fn`, `React` in `React.forwardRef`) is bound at the top level of the file: by an `import`, or by a function, class, enum, namespace or variable declared there (a destructured name counts) | `runs.filter(…)` inside a function, `this.x(…)`, `setTimeout(…)` name nothing |
| (c) it does something | the function's body contains a call, a `new`, a JSX element, a tagged template, an `await` or a `yield` | `useStore((s) => s.tasks)` names nothing |

What it is **not**, and stays so: a named function expression in the same place (`memo(function Memo() {})` is the def `Memo` already,
by its own name); a class expression; `let` and `var`.

**Names.** The def's qualname is made as for any def at that place: `record` at the top of a file, `Panel.<locals>.onSave` inside the
function `Panel`, `C.handle` in a class. **The def opens no scope**: a function, class or method written inside it is named exactly as
it is today. This is what `property_arrow` already does for an arrow in a `const` object literal (D21), for the same reason: a
published name does not change.

**The parent stays too.** `Def.parent` of a def written inside a wrapped function is what it was (the def around the wrapped
function, or none), as with `property_arrow`. The call tree does not read `parent`: it is right through the hand-over of W1b. Making
`parent` point at the wrapped def while the qualname stays short is possible later and changes nothing stored, since `parent` is
computed on every read. ([05](05-the-options.md) §2 said S1 makes `parent` right; the built precedent keeps it, and W1 follows the
precedent.)

**One consequence to know.** A new def can take a qualname that an existing def of the file already has (`record` inside `make`, and a
`function record` lower in the file). The existing def's `occurrence` then moves from 1 to 2. Proof 3 counts how often.

## 3. Where the code changes

All in `languages/typescript/crates/typescript-syntax/src/`.

| File, function | Change |
|---|---|
| `sem.rs` (the only module that may import tsrs) | `NodeKind` gains what the rule reads: a call, a property access, an import declaration, and the kinds filter (c) looks for. New readers: the arguments of a call, the callee of a call (`expression` may already give it), the names a file binds at its top level. No tsrs type leaves the module |
| `outline.rs`, new `fn wrapped(&self, init) -> Option<Wrapped>` | the whole rule of §2 in one place: returns the function's node and the callee text. Nothing else in the crate decides what "wrapped" means |
| `outline.rs`: `variable_statement`, `property`, `property_assignment` | each gets one arm, after the arm for a held arrow and before the fallback `self.visit(init)`: when `wrapped(init)` answers, add the def |
| `outline.rs`, adding the def | with `Walker::add` (no frame), then `self.visit(init)`: the spine's other arguments and the function's body are searched for defs as before. `Entry.node` is the **function's** span, so the analysis finds the body |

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

## 5. The fixtures

`crates/typescript-syntax/tests/fixtures/`: `ts/wrapped.ts`, `tsx/wrapped.tsx`, `js/wrapped.js`. Write the expected outline by hand
first; bless only to compare.

| Case | Expected |
|---|---|
| `const a = wrap(() => { run(); })` with `wrap` imported | Function `a`, wrappers `wrap` |
| `const b = ns.fn("b")(function* () { yield* run(); })` | Function `b`, wrappers `ns.fn` |
| `const c = ns.gen(function* () { … }).pipe(ns.tag("c"))` | Function `c`, wrappers `ns.gen` |
| `const d = wrap(() => { run(); }, [dep])` (something after the function) | Function `d` |
| a wrapped function **inside** a wrapped function, and inside a declared function `outer` | `e` (short), and `outer.<locals>.f` |
| a declared function and a held arrow **inside** a wrapped function | named exactly as before W1 (the frozen case) |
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
| `const s = a.pipe(ns.map((x) => run(x)))` (the function is an argument of an argument) | none |
| `.tsx`: `const Fwd = forwardRef((props, ref) => <div />)`, `const Page = lazy(() => import("./Page"))` | `Fwd`; `Page` (a def: `import(…)` is a call, said in the snapshot's comment) |
| `.js`: `const { wrap } = require("lib"); const t = wrap(() => { run(); })` | Function `t` |
| a marker in the JSDoc block above `const a = wrap(…)` | read as `a`'s marker; `plan_marker` on `a` writes it there |
| the file cut every 50 bytes (the shared runner) | no panic |

## 6. The proof

In order. Each is reported with its numbers.

1. **The crate's tests.** `cargo test -p typescript-syntax` green, and it still does not compile the type checker. The new snapshots are
   read line by line against the table of §5.
2. **Nothing existing moved, on fixtures.** `git diff` on `tests/snapshots/` shows added lines only (new defs, and `wrappers` on them).
3. **Nothing existing moved, on real code.** The `outline` of every file, with the CLI before W1 and after it, on T3 Code, the V-NOC
   frontend, vscode `src` and the compiler's `src`: every def of the old outline is in the new one with the same qualname, kind, range,
   name range, parameters, marker and parent. Reported apart: how many existing defs changed **occurrence** (§2), with the files. The
   reviewer runs this (the coder cannot see V-NOC); the coder leaves the two binaries in the corpus folder's `bin`.
4. **The count agrees with the measure.** New defs per codebase against [07](07-w0-measure-and-spikes.md) §2.1 (3,142 · 620 · 176 · 494),
   and the first twenty callees. A difference over a few percent is explained case by case: the script and the outline are two
   programs.

## 7. The measure

Recorded in `languages/typescript/engine/14-wrapped.md`:

| What | Where |
|---|---|
| defs per codebase, before and after | proof 3's two runs |
| existing defs whose occurrence moved | proof 3 |
| time to outline every file of vscode `src`, before and after (the fast crate must stay fast: the rule adds one pass over the top-level statements and a walk of each candidate's body) | three runs each, the median |

## 8. Stop and ask

- An existing def changes its qualname, range or parent anywhere in proof 2 or 3.
- The occurrence of an existing def moves in more than a handful of files.
- The count is far from the measure and the reason is the rule, not the script.
- `sem.rs` cannot give a reader the rule needs without a tsrs type leaving the module.

Next: [09 step W1b, ownership](09-w1b-ownership.md)
