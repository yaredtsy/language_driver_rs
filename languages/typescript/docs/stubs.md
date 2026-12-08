# TypeScript and JavaScript stubs

A **stub** is a small TOML file that says what a library function does with the values it is given: "`memo(c)` gives back `c`",
"the component `forwardRef(render)` makes calls `render`". The analyzer never reads a library's code, so without a stub a value that goes
into a library is lost there. A stub is data: it cannot run, and it can add an edge to a call graph, never a def.

**What this version does with a stub: it reads it, checks it, and reports what is wrong. It uses no row yet**, so no tree changes.
`stubs check` says so of every sentence ("read; not used by this version"). The first release that uses rows reads the two sentences
marked **fixed** below; the others are read by the step that needs them and may change until then.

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
| `module` | fixed | the module that **declares** the function (`effect/Effect`, not `effect`); if that file cannot be imported, the public module that re-exports it |
| `name` | fixed | the exported name; dots go into a namespace or an interface (`Service.of`); each `()` at the end is one more call: `fn()` is the call of what `fn(…)` gave, written right after it (`Effect.fn("x")(f)`) |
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
ones, then the one it reads from the function's types (from the first release that uses rows; this one uses none). A row replaces the ones below it whole; sentences are not merged.

Shipped in this version: `react.toml` (`memo`, `forwardRef`), the rows above. More are added by the release that first uses their words.

## The command

```sh
typescript-cli stubs check <dir> <file> [--stubs <folder>]… [--no-shipped-stubs]
typescript-cli calls <dir> <file> … [--stubs <folder>]… [--no-shipped-stubs]
```

- `--stubs <folder>`, repeatable: every `*.toml` directly in the folder, in name order; folders in the order given.
- `--no-shipped-stubs`: leave out the shipped files.
- `stubs check` prints, per file, its rows, its problems, and the sentences this version does not use, then exits 1 if there was a
  problem or a folder or file it could not read, 0 otherwise. In this version it does not load the project; `<dir> <file>` are taken
  so the command keeps its shape when it learns to say which library function each row found.
- `calls` prints stub problems on stderr and goes on; its output and exit code do not depend on them. Every other command refuses the
  two flags.

Example: a folder with one good and one bad file.

```
$ typescript-cli stubs check . x.ts --stubs my-stubs
stubs/react.toml (shipped): 2 rows
stubs/react.toml:5: memo: "arg0 -> return" read; not used by this version
stubs/react.toml:11: forwardRef: "return wraps arg0" read; not used by this version
my-stubs/a-good.toml: 1 row
my-stubs/a-good.toml:4: memo: "arg0 -> return" read; not used by this version
my-stubs/b-bad.toml: 1 row
my-stubs/b-bad.toml:12:9: a flow into an argument, `outer.argN` or `this`: a call cannot change what its caller holds
my-stubs/b-bad.toml:4: wrap: "return wraps arg0" read; not used by this version
$ echo $?
1
```

A file's problems come first, then its sentences in line order.

## For a program that uses the library crate

`Project::open` and `Session::open` use the shipped stubs. To give others, read the files yourself (the library never opens a file)
and pass their text:

```rust
let (stubs, problems) = Stubs::shipped().with(&[("my-stubs/zustand.toml", text.as_str())]);
let session = Session::open_with(root, file, options, stubs)?;
```

`Stubs::none()` is what every release before stubs did. The stubs belong to the program, not to a request: a session keeps them for its
life, rebuilds included. When a stub file changes, open a new session. `Stubs::report()` gives what `stubs check` prints.
