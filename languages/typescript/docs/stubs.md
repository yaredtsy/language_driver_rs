# TypeScript and JavaScript stubs

A **stub** is a small TOML file that says what a library function does with the values it is given: "`memo(c)` gives back `c`",
"the component `forwardRef(render)` makes calls `render`". The analyzer never reads a library's code, so without a stub a value that goes
into a library is lost there. A stub is data: it cannot run, and it can add an edge to a call graph, never a def.

**What this version does with a stub: it reads it, checks it, finds the library function each row names in your project, and
uses two sentences** to link a call of a **wrapped name** to the function written inside the wrapper (W2). With
`const save = wrap(() => { … })`, a call `save()` (or `<Save />`) reaches the def `save` when the row of every wrapping call says the
name is the function: `flow = ["arg0 -> return"]` (it gives back its argument) or `wraps = ["return wraps arg0"]` (what it gives calls
its argument with the same arguments). The row is yours, a shipped one, or the one read from the wrapper's own types: `<T>(f: T): T` is
the first (React's `useCallback`), a function whose argument and result take the same parameters is the second (Effect's
`Effect.fn("x")(…)`). A row with no sentence (`flow = []`) says the wrapper gives something else, and the call stays a leaf. A wrapping call
that is not the whole value (`wrap(f).bind(x)`, `wrap(f)(opts)`) is not linked; it is counted `wrapped_call_not_outermost`. This
changes the default trees, with or without the context layer. `stubs check` says of every other sentence "read; not used by this
version", and `stubs missing` lists the library functions worth a row. The words marked **fixed** below are the ones a release reads;
the others are read by the step that needs them and may change until then.

**A row is believed.** Nothing checks a W2 row against the types: a row that says `memo` gives back its argument is right exactly where
the types cannot say so, so a check would refuse it. A wrong row draws a wrong edge, at a call the engine could not resolve, and nowhere
else: it cannot rename or move a def or change a call the engine resolved.

Every rule below is a test: `crates/typescript-analysis/src/stubs/` (one fixture per refusal under
`crates/typescript-analysis/tests/fixtures/stubs/parse/`) and `crates/typescript-cli/tests/stubs.rs` (the command's output).

## A file

```toml
format  = 1                  # required: the version of this format
package = "react"            # required: the npm package every row of the file is about

# memo(component) gives back the component itself.
[[function]]
module = "react"             # the module that declares the function, written as an import would write it
name   = "memo"
flow   = ["arg0 -> return"]

# forwardRef(render) gives a component that calls render with the props and the ref.
[[function]]
module = "react"
name   = "forwardRef"
wraps  = ["return wraps arg0"]
```

| Part | Status | Rule |
|---|---|---|
| TOML, `format = 1`, `package` | fixed | `format` other than `1`: the file is refused whole, never half-read |
| `[[function]]` | fixed | one call of the function |
| `[[type]]` | may change | any value of a library type; its only place is `this` |
| `module` | fixed | the module that **declares** the function (`effect/Effect`, not `effect`); if that file cannot be imported, the public module that re-exports it. A module declared with `declare module "fs" { … }` (as `@types/node` does) is named as written (`fs`, `node:sqlite`). A global of TypeScript's own libraries (`JSON.stringify`, `Promise.then`, `console.log`) has the module `typescript:lib` |
| `name` | fixed | the name the module exports it by, not the name it is declared with: `react` · `useState`, though `@types/react` declares `React.useState`; `effect/Deferred` · `await`, though Effect declares `_await`. Dots go into a namespace or an interface (`Service.of`); each `()` at the end is one more call: `fn()` is the call of what `fn(…)` gave, written right after it (`Effect.fn("x")(f)`) |

`stubs missing` (below) prints the module and name a row needs; copy them.
| `flow`, `wraps`, `keeps` | see below | lists of sentences; each may be left out |
| a row with no sentence (`flow = []`, or no field) | fixed | "this function does nothing with values": once rows are used, it switches off what the analyzer would read from the function's types |
| any other field | fixed | an error with its line: `flows = […]` is not quietly ignored |

A row is about every form of a call of its name: `Effect.fn("x")` and `Effect.fn(body)` share the row `fn`. Write a row only when its
sentences are true for every form.

## Sentences

A **place** is where a value is, seen from one call:

| Place | Is | Status |
|---|---|---|
| `arg0`, `arg1`, … | the call's arguments | fixed |
| `return` | what the call gives | fixed |
| `this` | the receiver, `x` in `x.f()`; in a `[[type]]` row, the value itself | may change |
| `outer.arg0`, … | in a row whose name ends in `()`: an argument of the call before | may change |
| `key(arg0)`, `key(return)`, … | the value a library stores under the name written at that place (an Effect service class, a React context) | may change |

A **step** goes further into a place, joined with dots (`arg0.return`, `return.member(getState).return`). All steps may change:

| Step | After | Is |
|---|---|---|
| `.return` | a function | what it gives when called |
| `.param0`, … | a function | what it is given when called |
| `.result` | a program (a promise, an Effect) | what it gives when run: what `await` or `yield*` of it is |
| `.member(name)` | an object | its member `name` |

The three sentences:

| Field | Sentence | Means | Status |
|---|---|---|---|
| `flow` | `"A -> B"` | the value at `A` is also at `B` | `"arg0 -> return"` fixed; the rest may change |
| `wraps` | `"A wraps B"` | the function at `A`, when called, calls the function at `B` with its arguments | `"return wraps arg0"` fixed; the rest may change |
| `keeps` | `"A"` | the function does not write a member of the object at `A` | may change |

Spaces: any number around `->` (none included), at least one around `wraps`, any at the ends; none inside a place. A tab is not a space.
Numbers have no leading zero (`arg0`, `arg12`, not `arg01`).

"Fixed" means a release reads the word and tests it; "may change" means no release has used it yet. Before 1.0.0 any word, fixed or
not, may still change when a better design needs it: the release notes say so, and `stubs check` reports what a new version no longer
reads. From 1.0.0, a file that is valid keeps its meaning in every later version.

## What is refused, and why

A refused sentence skips its whole row (the file's other rows are kept), and is reported with its file, line and column:

| Refused | Why |
|---|---|
| text that does not follow the grammar above | reported at the character where reading stopped, when the string is on one line with no escape; otherwise at its opening quote |
| `this` in a `[[function]]` row whose name has no dot | there is no receiver |
| in a `[[type]]` row, any place but `this` and `key(this)` | a value of a type has no other place |
| `outer.argN` in a name that does not end in `()` | there is no call before |
| a flow into `argN`, `outer.argN` or `this` with no step (`"return -> arg0"`) | a call cannot change what its caller holds |
| `key(…)` inside `key(…)`, a step inside `key(…)` (`key(arg0.member(x))`), or after it | a key is a name written at the call, and holds one value |
| `key(…)` in `wraps` or `keeps` | a key is not a function or an object |
| a `name` that is not names joined by dots, then any number of `()` (`Service..of`, `f().g`) | |

The file is refused whole (one problem, no row) when it is not TOML, has an unknown field, lacks a required field (`format`,
`package`, or a row's `module` or `name`), or has a `format` other than `1`.

## Which rows are used

The analyzer has three sources of rows, and for one call uses the first that has a row for the function: **yours**, then the **shipped**
ones, then the one it reads from the function's types (the classes above; it is read for any function, a library's or one of your project's own, such as a `memoizeOne` you wrote). A row replaces the ones below it whole; sentences are not merged.

Shipped in this version: `react.toml` (`memo`, `forwardRef`), the rows above. More are added by the release that first uses their words.

## The command

```sh
typescript-cli stubs check <dir> <file> [--stubs <folder>]… [--no-shipped-stubs]
typescript-cli stubs missing <dir> <file> [--stubs <folder>]… [--no-shipped-stubs]
typescript-cli calls <dir> <file> … [--stubs <folder>]… [--no-shipped-stubs]
```

`<dir> <file>` open the project as `calls` does: the `tsconfig.json` of `<dir>`, and `<file>` inside it.

- `--stubs <folder>`, repeatable: every `*.toml` directly in the folder, in name order; folders in the order given.
- `--no-shipped-stubs`: leave out the shipped files.
- `stubs check` loads the project and looks up each row in it. A row is
  - **matched**: its module and name were found; it prints the declaration (file and line, and how many when there are overloads);
  - **idle**: its module is not in this program (the library is not installed, or nothing imports it); harmless, a row for a library
    you do not use;
  - **broken**: the module is there and has no such name. Usually a misspelled name, or the declaring module where the public one was
    meant (or the reverse).

  Per file it prints the counts, then each row of yours with its state (a shipped row only when it is broken), its problems, a
  **clash** (two of your rows, spelled differently, on one function: the first by file and line is used), and the sentences this
  version does not use. It exits 1 on a problem in a file, a folder or file it could not read, a broken row of yours, a clash between
  your rows, or a project that does not open; 0 otherwise. An idle row is not an error.
- `stubs missing` lists the library functions your project calls that **no row describes**, and whose calls either **give a function**
  (an arrow, a function or class written in the call, or a name holding one) or **use the value** that comes back (call it, or read a
  member of it): the calls where a row could change the graph. Most calls first. Each line gives the module and name to write in a row,
  and the declaration in parentheses. When no module can name the function (a global a package declares, a member of a type no module
  exports) the line gives the declaring file and says `(no module a row can name)`. It resolves every call of the project, so on a
  large project it takes seconds (T3 Code's server: 7 s, 1.3 GB). It exits 0.
- `calls` prints stub problems on stderr and goes on; its output and exit code do not depend on them. Every other command refuses the
  two flags.

Example: a folder of rows, checked in its project (the sentence lines left out):

```
$ typescript-cli stubs check . src/main.ts --stubs stubs --no-shipped-stubs
stubs/rows.toml: 13 rows: 9 matched, 2 idle, 2 broken
stubs/rows.toml:5: id: matched: node_modules/lib/Tools.d.ts:1
stubs/rows.toml:10: Tools.id: matched: node_modules/lib/Tools.d.ts:1
stubs/rows.toml:10: Tools.id: clashes with stubs/rows.toml:5 on node_modules/lib/Tools.d.ts:1; that row is used
stubs/rows.toml:20: x: idle: the module "lib/Unused" is the file node_modules/lib/Unused.d.ts, which this program does not hold
stubs/rows.toml:25: nope: broken: the module "lib/Tools" has no export "nope"
stubs/rows.toml:30: over: matched: node_modules/lib/Tools.d.ts:6 (3 declarations)
stubs/rows.toml:45: useCallback: matched: node_modules/@types/react/index.d.ts:4
stubs/rows.toml:50: React.useCallback: broken: the module "react" has no export "React"
…
$ echo $?
1
```

And what is worth a row:

```
$ typescript-cli stubs missing . src/main.ts
 sites  given a function  value used  library function
     2                 2           0  pkg: configure                                      (node_modules/pkg/index.d.ts:2)
     1                 1           0  amb: on                                             (node_modules/amb/index.d.ts:3)
     1                 1           0  node_modules/other/internal/secret.d.ts: Thing.run  (no module a row can name)
     1                 0           1  other: make                                         (node_modules/other/index.d.ts:2)
     1                 1           0  pkg: hidden                                         (node_modules/pkg/internal/impl.d.ts:1)
…
```

`pkg: hidden` is declared in `pkg/internal/impl.d.ts`, which `pkg`'s `exports` does not let you import, so the row names `pkg`.

A file's problems come first, then its sentences in line order.

## For a program that uses the library crate

`Project::open` and `Session::open` use the shipped stubs. To give others, read the files yourself (the library never opens a file)
and pass their text:

```rust
let (stubs, problems) = Stubs::shipped().with(&[("my-stubs/zustand.toml", text.as_str())]);
let session = Session::open_with(root, file, options, stubs)?;
```

`Stubs::none()` is what every release before stubs did. The stubs belong to the program, not to a request: a session keeps them for its
life, rebuilds included. When a stub file changes, open a new session. `Project::stubs_report()` gives what `stubs check` prints (each
row's state, problems, clashes), and `Project::stubs_missing()` what `stubs missing` prints; both own their data.
