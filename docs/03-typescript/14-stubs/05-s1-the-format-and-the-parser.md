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

**Depends on:** S0's spike 3 and the owner's answer to Q-ST2 (D83: the format is fixed in two parts). **Changes no graph**: nothing
reads a row yet.

**Decided before step 1 (2026-12-08, supervisor; read against the code at `5cadfba`):**

1. `key(…)` holds a base with no step (`key(arg0)`, `key(return)`, `key(this)`, `key(outer.arg0)`), never `key(arg0.member(x))`:
   [03](03-the-design.md) §2.5 already says a key is a name written at the call, and a step names no expression. The type says it (§2).
2. A flow's right side may not be **any** place the caller holds with no step: `argN`, `outer.argN`, `this`. Before, only `argN` was
   refused.
3. `StubProblemKind` is public with `StubProblem` (it is the type of a public field), and `#[non_exhaustive]`.
4. `toml` comes in at step 2, where it is first used, not at step 1.

Points 1 and 2 refuse more. That was written as "safe only now" under [03](03-the-design.md) §2.6; since D90 (2026-12-08) that rule
starts at 1.0.0, and before it a refusal may be added or dropped when it pays.

## 1. What S1 builds

A stub file's text becomes data, with a list of what could not be read. The shipped files exist, with the rows spike 3 wrote. The CLI
can read a user's folder and print the problems. No engine is touched: every file of this step compiles without tsrs.

## 2. The types

In `typescript-analysis/src/stubs/model.rs`. Private to the crate except `Stubs`, `StubProblem` and `StubProblemKind`.

```rust
/// Every row the analysis may use: the shipped ones and the user's.
#[non_exhaustive]
pub struct Stubs { rows: Vec<Row>, digest: [u8; 16] }

struct Row {
    target: Target,
    origin: Origin,                 // { source: Shipped | User, file, line }: this field order is the sort order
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
enum Base { Plain(Plain), Key(Plain) }          // `key(key(…))` cannot be written down
enum Plain { Arg(u32), This, Return, Outer(u32) }
enum Step { Return, Param(u32), Result, Member(Box<str>) }

/// What was wrong in a stub file, and where.
#[non_exhaustive]
pub struct StubProblem { pub origin: String, pub line: u32, pub column: u32, pub what: StubProblemKind }
#[non_exhaustive]
pub enum StubProblemKind { … }                  // one variant per refusal of §3 and §4
```

> **🦀 A type that cannot hold the wrong thing.** With `Key(Box<Place>)` the parser would have to refuse `key(key(arg0))` by a check;
> with `Key(Plain)` there is no value of the type that means it, so no later code can meet one. The same trick removes the `Box`.

`digest` is `analyzer_core::graph::digest` of the rows in their sorted order, origins included (decided at step 3, 2026-12-08: one
copy of the rule core already has, JSON then XXH3-128, never `#[derive(Hash)]`; no new dependency). The session puts it in its stamp,
so a changed stub is a changed input ([03](03-the-design.md) §8). A moved row or a new comment line changes the origin and so the
digest: one reload more, never one less.

**As built (step 3, `a1f26f5`).** The digest goes through `Serialize` derived on the model types; `none()` is the digest of `[]`. Every
constructor ends in one `sorted()`, so the digest is never stale. `Row` derives `Ord`: target, then origin (source, file, line), then the
sentences. Problems sort by (origin, line, column, kind). `Stubs::rows()` (crate-private, for S2) is the one item still marked dead.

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

**As built (step 2, `ca9c7b7`, `toml` 1.2.3).**

- A row's `Origin.line` is the line of its `[[function]]` / `[[type]]` header: `toml` spans an entry of an array of tables from its
  header. A `Spanned<String>` spans the string with its quotes; `deny_unknown_fields` works through `Spanned`.
- The file's `package` goes into every row's `Target`; a row has no `package` field. A row with no `flow`, `wraps` or `keeps` is a row
  with no sentence.
- `FileNotReadable { message }` (not TOML, an unknown field, a missing field, a `format` that is not an integer) and
  `UnsupportedFormat { found }` give one problem and no row. **A missing `module` or `name` in one row drops the whole file**, as an
  unknown field in one row does: both are `toml`'s errors on the structs. Accepted: the file is wrong in its shape, not in a sentence,
  and it is loud. A bad name is `BadRowName`, at the `name` value, and skips the row.
- A grammar refusal is at its character only when the string is on one line and has no escape; otherwise, and for every other sentence
  refusal, at the opening quote.

> **🦀 `#[serde(deny_unknown_fields)]`.** By default serde ignores a field it does not know, so `flows = […]` (a typo) would read as a
> row with no sentence. With this attribute the same file is an error that names the field.

## 4. Reading a sentence

`place.rs`, written by hand (a dozen lines of grammar do not need a parser crate). Inside the parser a refusal is a
`Result<_, StubProblemKind>`: a problem is data handed back to the user, not an analysis step that failed (rule 8 is about the latter);
the public API of §6 never returns a `Result`.

```
flow     =  place "->" place
wraps    =  place "wraps" place
keeps    =  place
place    =  base ( "." step )*
base     =  "arg" N | "this" | "return" | "outer.arg" N | "key(" place ")"
step     =  "return" | "param" N | "result" | "member(" name ")"
N        =  "0" | [1-9][0-9]*            (fits in a u32)
name     =  [A-Za-z_$][A-Za-z0-9_$]*
```

Spaces are allowed only around `->` (any number, none included), around `wraps` (at least one, it is a word), and at the ends of
the sentence; none inside a place. Spacing never changes what a sentence says, so it is not a part of the format a later version could
need back. Every place has
one spelling, and printing a place gives it back (`Display`), so `read(print(p)) == p`.

Refused, each with a problem that says why:

| Refused | Why |
|---|---|
| `this` in a `[[function]]` row whose name has no dot, or anything but `this` and `key(this)` as a base in a `[[type]]` row | there is no such place |
| `outer.arg0` in a row whose name does not end in `()` | there is no call before |
| a `flow` whose right side is `argN`, `outer.argN` or `this` with no step (`"return -> arg0"`) | a call cannot change what its caller holds |
| `key(…)` inside `key(…)`, a step inside `key(…)`, or a step after `key(…)` | a key is a name written at the call, and holds one value |
| `wraps` or `keeps` with a `key(…)` | not a sentence about a function or an object |

**As built (step 1, `75d11cf`).** `place.rs` is 220 lines without its tests. What the code decided that the table above did not:

- A space is the space character only; a tab is refused.
- A grammar refusal (`NotASentence { offset }`) points at the byte where reading stopped; for a bad number, at its first digit
  (`arg01` and `arg4294967296` both give 3).
- The checks run in a fixed order, so a sentence with two faults always gives the same one: the grammar and the shape of `key(…)`
  first, then a key in `wraps` / `keeps`, then each place's base in order, then the flow's right side. `this -> return` in a row named
  `memo` is `ThisWithoutReceiver`.
- In a `[[type]]` row every base but `this` is `TypeRowBaseNotThis`, `outer.argN` included.
- The table's first row is two refusals, so there are six variants: `ThisWithoutReceiver`, `TypeRowBaseNotThis`,
  `OuterWithoutEarlierCall`, `FlowIntoCallerPlace`, `KeyNotABareBase`, `KeyInWrapsOrKeeps`, and `NotASentence` for the grammar.
- Every type is `pub(crate)` until step 3 exports `Stubs`, `StubProblem` and `StubProblemKind`: the `unreachable_pub` lint refuses `pub`
  inside a private module. The module carries `#[expect(dead_code)]` until then.

What a step is applied to (a function, an object, a program) is **not** checked here: the parser has no types. A step that does not
fit is found when the row is used, and counted (S3).

## 5. The shipped files

`languages/typescript/stubs/<name>.toml`, one per package, with the rows spike 3 kept. `shipped.rs` has one `include_str!` per file
and a list of them in a fixed order. Expected first files: `lib.toml` (the bundled libraries: `Function.bind`, the `keeps` rows),
`react.toml`, `effect.toml`. Which rows is S0's answer, not this file's.

Each row has a comment line above it that says, in words, what the library does. A shipped row with no fixture fails a test (§7).

**Which rows S1 ships (decided at step 3, 2026-12-08, from spike 3):** `react.toml` with `memo` (`flow = ["arg0 -> return"]`) and
`forwardRef` (`wraps = ["return wraps arg0"]`), and nothing else. They are the only written rows that drew an edge on their sites, and
they use only the two sentences D83 fixed. `gen`, `sync`, the key rows and the `keeps` rows are shipped by the step that reads their
words (S3, S4), each with its fixture then: a shipped row nobody reads would be a promise no code keeps. `lib.toml` and `effect.toml`
come with them.

A row's **fixture** is a project `typescript-analysis/tests/fixtures/stubs/shipped/<file stem>/` with a minimal `node_modules/<package>`
declaration (as `tests/fixtures/wrapped/node_modules/wrapkit` does) and one source file per row, named after the row (`memo.tsx`), that
calls it. In S1 the test checks only that it exists and calls the name; W2 turns it into a snapshot.

**As built (step 3, `a1f26f5`):** `react.toml` ships as above; `shipped.rs` is one `include_str!` list. The fixture's sources sit at the
project root (`tsconfig.json` includes `*.tsx`); its fake `react` is 7 lines (no `displayName`/`propTypes`, plain component return types,
`Ref<T>` = `{ current: T | null }`).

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
precision) does not carry them. The default is `Stubs::shipped()`.

**Chosen at step 4 (2026-12-08, read at `6da26c5`).** Today: `Project::open(root, file)` (in `lib.rs`; `Project` holds `sem`) and
`Session::open(root, file, options)`; a session rebuilds through `Project::open_tracked` after dropping the old project. Added, and
nothing changed, so V-NOC's driver and the 44 test call sites stay as they are:

```rust
impl Project { pub fn open_with(root: &Path, file: &Path, stubs: Stubs) -> Result<Project, OpenError>; }   // open = open_with(.., Stubs::shipped())
impl Session { pub fn open_with(root: &Path, file: &Path, options: Options, stubs: Stubs) -> Result<Session, OpenError>; }
```

`Project` holds its `Stubs` (crate-private reader for S2). `Session` keeps its own copy for rebuilds, since the project is dropped
before a rebuild and is gone while the session is lost; `Stubs` is `Clone` and small. **No way to change a session's stubs in S1**:
the session cannot read a stub file (rule 2: it is given text), so a caller whose stub files changed opens a new session. Whether S2
adds a `set_stubs` that drops only its row table (no program rebuild) is S2's to decide; the digest is what it would compare.

CLI (`typescript-cli`, the only place that opens a file):

- `--stubs <dir>` on `calls` and on the new `stubs` commands, repeatable: every `*.toml` directly in the folder, read in name order.
- `--no-shipped-stubs`.
- `stubs check <dir> <file> [--stubs <dir>]… [--no-shipped-stubs]`: in S1 it prints, per file, the rows read and the problems, and
  does **not** load the project (`<dir> <file>` are taken so that the command keeps its shape when S2 adds the matching). Exit code 1
  when there is a problem, 0 otherwise. On `calls`, problems are printed to stderr and the request goes on.
- If Q-ST2 is answered as [03](03-the-design.md) §2.6 proposes: `stubs check` prints "read; not used by this version" for a row with a
  sentence that no step of this version reads. Which sentences a version reads is **one** table in `stubs/model.rs`, empty in S1 and
  filled by W2, S3 and S4. The same table gives the guide of step 5 its "fixed" and "may change" marks.

**As built (step 4, `c8d2c5c`; 657 / 0 / 13).** The two `open_with` as chosen; `Session` stays `Send` (a test says so). What this
version reads is `READ_SENTENCES` (empty) and `READS_ROW_WITHOUT_SENTENCE` (false) in `stubs/model.rs`. The CLI prints from
`Stubs::report() -> Vec<StubFile>` (`StubFile { origin, shipped, rows, unread: Vec<UnreadSentence> }`, `UnreadSentence { line, name,
sentence: Option<String> }`, both `#[non_exhaustive]`) and `Display for StubProblemKind`; no `Row` or `Place` is public. `report` lists
the files that gave a row; the CLI adds the user's files that gave none (it knows what it read). A refused row is not counted. On
`calls`, stub problems and unreadable folders go to stderr and change neither stdout nor the exit code. `--stubs` with no value is a
usage error (exit 2), and so is a stub flag on a command that does not take one. Step 4b (prompt given): a file's lines in line order,
`1 row`, `outline` refuses the flags.

Example, one good and one bad user file (`stubs check . x.ts --stubs tests/fixtures/stubs/two`, exit 1; shown as 4b will print it, in line order with `1 row`):

```
stubs/react.toml (shipped): 2 rows
stubs/react.toml:5: memo: "arg0 -> return" read; not used by this version
stubs/react.toml:11: forwardRef: "return wraps arg0" read; not used by this version
tests/fixtures/stubs/two/a-good.toml: 1 row
tests/fixtures/stubs/two/a-good.toml:4: memo: "arg0 -> return" read; not used by this version
tests/fixtures/stubs/two/b-bad.toml: 1 row
tests/fixtures/stubs/two/b-bad.toml:12:9: a flow into an argument, `outer.argN` or `this`: a call cannot change what its caller holds
tests/fixtures/stubs/two/b-bad.toml:4: wrap: "return wraps arg0" read; not used by this version
```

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

| # | Do | Proof | Status |
|---|---|---|---|
| 1 | `stubs/model.rs` (the place and sentence types, `StubProblemKind`), `place.rs` with its tests | the sentence tests | accepted `75d11cf` |
| 2 | `toml` in the workspace; `parse.rs`, problems with lines | the problem fixtures | accepted `ca9c7b7` |
| 3 | the shipped files and `shipped.rs`; `Stubs::shipped`, `none`, `with`; the digest | the shipped-file tests | accepted `a1f26f5` |
| 4 | the stubs given where a program is opened; the CLI's `--stubs`, `--no-shipped-stubs`, `stubs check` (reading only) | the whole suite unchanged; `stubs check` on a folder with one bad file | accepted `c8d2c5c` + 4b `cff7620` |
| 5 | (supervisor) `languages/typescript/docs/stubs.md`: the format as built, for a user | reviewed | **done** 2026-12-08 |

Next: [06 step S2](06-s2-finding-the-function.md)
