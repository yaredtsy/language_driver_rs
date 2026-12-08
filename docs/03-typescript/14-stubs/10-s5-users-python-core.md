# 03.14.10 Step S5: users, Python, core

```
S5  (an outline)
├── 1. the user's guide ────────── how someone writes a stub for their own library
├── 2. Python's six rows ───────── the second language
├── 3. the move to `core/`
├── 4. versions of a library
├── 5. keeping the shipped files true
├── 6. later, not planned
└── 7. steps
```

> **This file is an outline.** Parts 1 and 5 can be done as soon as S2 is built; parts 2 and 3 need a Python build, which is large on
> this machine (ask the owner about the disk first; never from a second checkout).

## 1. The user's guide

`languages/typescript/docs/stubs.md`, written by the supervisor from the code as built (S1 starts it, each step adds its part). What a
user must be able to do from that one file:

```
1. see what is missing      typescript-cli stubs missing . src/main.ts
2. write a file             <their folder>/acme.toml
                                format = 1
                                package = "acme"
                                [[function]]
                                module = "acme/tools"
                                name   = "wrap"
                                flow   = ["arg0 -> return"]
3. check it                 typescript-cli stubs check . src/main.ts --stubs <their folder>
                                acme.toml:5  matched: node_modules/acme/dist/tools.d.ts:31, 17 calls in this project
4. look at the tree         typescript-cli calls . src/main.ts --stubs <their folder>
```

It says, in this order: when a stub is needed and when it is not (a package whose code is in the project needs none; a function whose
types already say it needs none); the three sentences with one example each; the places and the steps; what `matched`, `idle` and
`broken` mean; what happens when a row is wrong (the mark on the site); and that a stub cannot change a name.

**Where the folder is** is the driver's choice, in the other repository: the analyzer takes texts, not a path (rule 2). The hand-off
note to V-NOC says: pass every `*.toml` of the project's stub folder, in name order, with the path as the origin; show the problems to
the user; re-read when a file changes.

**The user's own packages.** Three cases:

| The package is | A stub is |
|---|---|
| source inside the project's root (a monorepo package) | not needed: its code is read |
| built `.d.ts` in `node_modules`, written by the same team | needed for what its types do not say. The file can live in the consuming project |
| the same, and the team wants every consumer to have it | later: a stub shipped **inside** the package (§6) |

## 2. Python's six rows

Python has a table of library behaviour compiled in today (`python-analysis/src/sem/mod.rs`):

```rust
pub(crate) const SIGNATURE_KEEPING: &[&str] = &["functools.wraps", "functools.lru_cache", "functools.cache",
    "builtins.classmethod", "builtins.staticmethod", "builtins.property.setter"];
```

read by `decorator_changes_signature` (`interp/bind.rs`): a decorator in the list keeps the function's signature, so the decorated name
is the function. That is `wraps: return wraps arg0`, or `flow: arg0 -> return`, said in code. S5 writes them as rows:

```toml
format  = 1
package = "python:stdlib"

[[function]]
module = "functools"
name   = "lru_cache"
wraps  = ["return wraps arg0"]
```

- Python names a library function by its dotted qualified name (`sem/qname.rs`), so a row's `module` + `name` is that name, and
  matching is a string compare on the definition's qualified name: no import alias problem, because the name comes from the definition.
- The proof: Python's suite unchanged with the six rows in a file and the constant deleted. Then a Python user can add a decorator of
  their own library, which they cannot today.
- `[check]` each of the six: which sentence is true of it (`functools.wraps(f)` is curried: `wraps()`).

## 3. The move to `core/`

Rule 5: code moves into `core/` when two languages have it, written and tested. After §2, `stubs/model.rs`, `place.rs` and `parse.rs`
are used by two languages and move to `analyzer-core` as they are (they were written with no engine in them, [03](03-the-design.md) §8).
What stays in each language: the matching (`sem/stubs.rs`), the shipped files, the derived classes.

`core/` then depends on `toml`. If Q-ST4 says no to that, the parser stays a small crate of its own beside `core/`
(`core/analyzer-stubs`), and `analyzer-core` keeps only the types.

## 4. Versions of a library

v0 has no version field. The guard is `stubs check`: a row that no longer fits its library is `broken`. When a second major version
of a library needs **different** rows (not before), a file gains:

```toml
versions = ">=4, <5"     # read against the installed package's own version
```

and two files may exist for one package. The `semver` crate is in `languages/rust/Cargo.lock`. flow-typed and Clang's API notes both
version this way, and both needed it only once a library had changed under them.

## 5. Keeping the shipped files true

- Every shipped row has a fixture against a fake package (in CI), and is checked against the real package by hand at a release:
  `stubs check` on the Effect probe, on T3 with Effect linked and on V-NOC must show no `broken` row.
- `stubs check --used` on those projects lists rows that no call used: candidates to delete.
- A row is added to a shipped file only with: the library's declaration it names (file and line at a stated version), one sentence
  saying what the library does and how that is known (its documentation or its source), and a fixture.
- The files say which version of the library they were checked against, in a comment at the top.

## 6. Later, not planned

| | Why later |
|---|---|
| a stub shipped inside a package (a field in its `package.json`, or a known file name) | nobody asked; and it needs a rule for a package that lies about itself. Data cannot run, so loading is safe; trusting is another matter |
| a shared repository of community stubs | flow-typed's and Sorbet's road; a product decision |
| `stubs suggest <package>`: print the derived rows of a package as a file to edit | cheap after S2; useful only once users write stubs |
| deriving more from the types: a library type's "what it holds" (`Promise<T>`, `Effect<A>`), so that every combinator of C8 is derived | large, and unsound where a library casts. The census of S0 says how much ground it would cover |
| the parameter of a callback (C15, C20) | TC7 and TC9 of the context layer |
| the exact provider of a context (C14) | [09](09-s4-keys-and-services.md) §3 |

## 7. Steps

| # | Do | Proof |
|---|---|---|
| 1 | (supervisor) `docs/stubs.md` complete; the hand-off note for V-NOC's driver | a person who has not read this plan writes a working stub from it |
| 2 | Python: the six rows as a file; `decorator_changes_signature` reads rows | Python's suite unchanged |
| 3 | the three neutral files move to `core/`; both languages use them | every language's tests green (rule 5) |
| 4 | the release checklist of §5 written into the tag notes' template | used at the next tag |

Next: [11 the steps on one page](11-steps-and-decisions.md)
