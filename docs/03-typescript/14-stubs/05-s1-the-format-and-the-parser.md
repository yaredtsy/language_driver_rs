# 03.14.5 Step S1: the format and the parser

```
S1  (no engine; no change to any graph)
├── 1. what S1 builds
├── 2. the types
├── 3. reading a file ──────── TOML → rows and problems
├── 4. reading a sentence ──── "arg0.return -> return" → Sentence; what is refused
├── 5. the shipped files
├── 6. the public API and the CLI
├── 7. fixtures and tests
└── 8. steps
```

**Depends on:** S0's spike 3 and the owner's answer to Q-ST2 (the format is fixed). **Changes no graph**: nothing reads a row yet.

## 1. What S1 builds

A stub file's text becomes data, with a list of what could not be read. The shipped files exist, with the rows spike 3 wrote. The CLI
can read a user's folder and print the problems. No engine is touched: every file of this step compiles without tsrs.

## 2. The types

In `typescript-analysis/src/stubs/model.rs`. Private to the crate except `Stubs` and `StubProblem`.

```rust
/// Every row the analysis may use: the shipped ones and the user's.
#[non_exhaustive]
pub struct Stubs { rows: Vec<Row>, digest: u64 }

struct Row {
    target: Target,
    origin: Origin,                 // which file and line it was read from, and Shipped or User
    flow: Vec<Flow>,                // "A -> B"
    wraps: Vec<Wraps>,              // "A wraps B"
    keeps: Vec<Place>,
}

struct Target {
    kind: TargetKind,               // Function | Type
    package: Box<str>,
    module: Box<str>,               // as an import writes it
    name: Vec<Box<str>>,            // "Service.of" → ["Service", "of"]
    calls: u32,                     // 0 for `fn`, 1 for `fn()`: how many `()` end the name
}

struct Place { base: Base, steps: Vec<Step> }
enum Base { Arg(u32), This, Return, Outer(u32), Key(Box<Place>) }
enum Step { Return, Param(u32), Result, Member(Box<str>) }

/// What was wrong in a stub file, and where.
#[non_exhaustive]
pub struct StubProblem { pub origin: String, pub line: u32, pub column: u32, pub what: StubProblemKind }
```

`digest` is the xxhash of the rows in their sorted order (`xxhash-rust` is in the lockfile since D57). The session puts it in its
stamp, so a changed stub is a changed input ([03](03-the-design.md) §8).

> **🦀 `Box<str>` and not `String`.** A `String` can grow, so it carries a length and a capacity. These names never change after
> parsing, so `Box<str>` (a pointer and a length) says "fixed text" and is one word smaller. The layer's own types use it the same way.

## 3. Reading a file

`parse.rs`: `fn read(origin: &str, text: &str, source: Source) -> (Vec<Row>, Vec<StubProblem>)`.

1. `toml::from_str` into private structs that mirror the file (`File { format, package, function: Vec<RawRow>, r#type: Vec<RawRow> }`),
   each with `#[serde(deny_unknown_fields)]`.
2. A file that is not TOML, or has an unknown field: **one** problem with the crate's line and column, and no row from that file.
3. `format` must be `1`. Any other number: one problem ("this analyzer reads format 1"), no row. A newer file is never half-read.
4. Each raw row becomes a `Row`: the name is split at dots, the trailing `()` are counted, every sentence is read by §4. A row with a
   sentence that cannot be read is skipped **whole** and gives one problem; the file's other rows are kept.
5. A row's line number: `toml`'s spans (`toml::Spanned`) give the byte offset of each field; the line is counted from the text.
   `[check]` that the locked version of `toml` has `Spanned` for a table in an array.

> **🦀 `#[serde(deny_unknown_fields)]`.** By default serde ignores a field it does not know, so `flows = […]` (a typo) would read as a
> row with no sentence. With this attribute the same file is an error that names the field.

## 4. Reading a sentence

`place.rs`, written by hand (a dozen lines of grammar do not need a parser crate):

```
flow     =  place "->" place
wraps    =  place "wraps" place
keeps    =  place
place    =  base ( "." step )*
base     =  "arg" N | "this" | "return" | "outer.arg" N | "key(" place ")"
step     =  "return" | "param" N | "result" | "member(" name ")"
```

Refused, each with a problem that says why:

| Refused | Why |
|---|---|
| `this` in a `[[function]]` row whose name has no dot, or anything but `this` and `key(this)` as a base in a `[[type]]` row | there is no such place |
| `outer.arg0` in a row whose name does not end in `()` | there is no call before |
| a `flow` whose right side is `arg…` with no step (`"return -> arg0"`) | a call cannot change what its caller passed |
| `key(…)` inside `key(…)`, or a step after `key(…)` | a key holds one value |
| `wraps` or `keeps` with a `key(…)` | not a sentence about a function or an object |

What a step is applied to (a function, an object, a program) is **not** checked here: the parser has no types. A step that does not
fit is found when the row is used, and counted (S3).

## 5. The shipped files

`languages/typescript/stubs/<name>.toml`, one per package, with the rows spike 3 kept. `shipped.rs` has one `include_str!` per file
and a list of them in a fixed order. Expected first files: `lib.toml` (the bundled libraries: `Function.bind`, the `keeps` rows),
`react.toml`, `effect.toml`. Which rows is S0's answer, not this file's.

Each row has a comment line above it that says, in words, what the library does. A shipped row with no fixture fails a test (§7).

## 6. The public API and the CLI

`lib.rs` exports:

```rust
impl Stubs {
    /// The rows compiled into the analyzer.
    pub fn shipped() -> Stubs;
    /// No row at all: what every release before stubs did.
    pub fn none() -> Stubs;
    /// These rows, and the ones of the given texts. `origin` is what a problem will say (a path, as the caller knows it).
    pub fn with(self, files: &[(&str, &str)]) -> (Stubs, Vec<StubProblem>);
}
```

**The stubs belong to the program, not to a request.** A row is resolved to the library's declarations once per loaded program (S2),
so the `Stubs` are given where a project or a session is opened, and kept for its life; `Options` (per request: limits, marker,
precision) does not carry them. The default is `Stubs::shipped()`. `[check]` at step 4: the signatures of `Session`'s and the
project's constructors today (`session.rs`, `sem/project.rs`); the supervisor writes the chosen signature here before the prompt.

CLI (`typescript-cli`, the only place that opens a file):

- `--stubs <dir>` on `calls` and on the new `stubs` commands, repeatable: every `*.toml` directly in the folder, read in name order.
- `--no-shipped-stubs`.
- `stubs check <dir> <file> [--stubs <dir>]…`: in S1 it prints the problems and the number of rows read, per file. S2 adds the matching.
- If Q-ST2 is answered as [03](03-the-design.md) §2.6 proposes: `stubs check` prints "read; not used by this version" for a row with a
  sentence that no step of this version reads. Which sentences a version reads is **one** table in `stubs/model.rs`, empty in S1 and
  filled by W2, S3 and S4. The same table gives the guide of step 5 its "fixed" and "may change" marks.

## 7. Fixtures and tests

| Test | Shows |
|---|---|
| `stubs/parse`: one file per problem of §3 and §4, with the expected origin, line and kind | every refusal is reported where it is |
| a file with one bad row among three | two rows read, one problem |
| the five real cases of [03](03-the-design.md) §2.4 and the keys of §2.5 | each reads into the expected `Row`, printed and snapshotted |
| every shipped file | no problem; the rows are sorted the same on two reads |
| the digest | equal for the same rows in another file order; different when one sentence changes |
| `cargo tree -p typescript-syntax` | no `toml` under the fast crate |
| every existing test | unchanged: nothing reads a row |

## 8. Steps

| # | Do | Proof |
|---|---|---|
| 1 | `toml` in the workspace; `stubs/model.rs`, `place.rs` with its tests | the sentence tests |
| 2 | `parse.rs`, problems with lines | the problem fixtures |
| 3 | the shipped files and `shipped.rs`; `Stubs::shipped`, `none`, `with`; the digest | the shipped-file tests |
| 4 | the stubs given where a program is opened; the CLI's `--stubs`, `--no-shipped-stubs`, `stubs check` (reading only) | the whole suite unchanged; `stubs check` on a folder with one bad file |
| 5 | (supervisor) `languages/typescript/docs/stubs.md`: the format as built, for a user | reviewed |

Next: [06 step S2](06-s2-finding-the-function.md)
