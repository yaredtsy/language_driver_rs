# 03.14.6 Step S2: finding the function

```
S2  (engine side; still no change to any graph)
├── 1. what S2 builds
├── 2. a row → the library's declarations ── once per program
├── 3. a call → its row ──────────────────── a lookup, per site
├── 4. the derived classes ───────────────── one function, used by W2 and S3
├── 5. `stubs check`, complete
├── 6. `stubs missing`
├── 7. fixtures and tests
└── 8. steps
```

**Done 2026-12-10** (`62611de`..`4260788`, 705 / 0 / 13; step 7 by the supervisor). Engine items and measures:
[`engine/15-stubs.md`](../../../languages/typescript/engine/15-stubs.md) "S2"; the commands: [`docs/stubs.md`](../../../languages/typescript/docs/stubs.md).

**Depends on:** S1, and S0's spike 2 (which engine items resolve a module and list its exports). **Changes no graph.** After S2 the
analyzer can say, for any call into a library, which row describes it. Nothing uses the answer until W2.

**Decided before step 1 (2026-12-08, supervisor; read against the code at `6796dd9`).** This file was written before S1 was built and
before the spike was deleted. Where it disagreed with the code, the code and these points win; the sections below are fixed to match.

1. **The table lives in `Sem`, keyed by the declaration node.** `Sem` already keeps `P<Node>` keys for the life of the program
   (`FileDefs::def_of`, `Sem::bodies`), and a `P<…>` taken from the program lives exactly as long as `Sem`. So the identity of a
   declaration is its node, not (file, position): no second identity, and the `[check]` of §2 on positions is not needed. Nothing of
   it leaves `sem` (rule 4).
2. **Built on first use, not at open.** `Sem` gets a `OnceCell<Matched>`, built by the first caller with the program's `Stubs`, as
   `bodies` and `file_defs` are filled on first use. A program nobody asks about rows pays nothing (in S2: every request). The cell keeps
   the digest of the `Stubs` it was built from; a call with other stubs is a `debug_assert!` failure (the `Project` passes its own,
   always the same).
3. **The checker is passed in.** Every builder takes the `&mut Checker` its caller holds (one handle at a time, H1): `match_stubs` may
   run for the first time inside a caller that already holds one.
4. **A derived row is not a `Row`.** S1's `Row` needs a target (package, module, name) and an `Origin` of `Shipped` or `User`; a class
   read from a signature has neither. `row_at` answers a `RowRef`: `Written(index into Stubs::rows())` or `Derived(class)`. The sentences
   of a class are fixed (class 1: `arg0 -> return`; class 2: `return wraps arg0`) and the reader of W2 asks the `RowRef` for them.
5. **Class R is not built in S2.** Its sentence, `arg0.return -> return`, uses the step `.return`, which D83 leaves unfixed until S3,
   and spike 3 drew 0 edges with it (`useMemo`, all data). It comes with S3. S2 builds classes 1, 2 and 3.
6. **`stubs check` gives no call counts.** "17 calls in this project" is `--used`, S3's ([03](03-the-design.md) §9). In S2 nothing
   counts which calls a row is used at.
7. **`[[type]]` rows are matched to their declarations too** (the three states, printed by `stubs check`), and `row_at` never answers
   one. Matching a value by "is or extends" is S4's.
8. **A `new` is not a call of a row in S2**: `row_at` answers call expressions, JSX elements and tagged templates. No row written so
   far needs a construct, and a construct is drawn by its own rule today. When a row needs one, it is added (D90: no compatibility
   promise before 1.0.0; first written here as "now and later").
9. **No `set_stubs` in S2.** Nothing reads a row until W2, and no driver passes stubs of its own yet (V-NOC's driver calls `open`). It
   comes when a driver asks; with point 2 it is cheap (replace the `Stubs`, empty the cell, no program rebuild).
10. **An element access with a literal key is a name** (spike 2: the checker gives `id`'s symbol for `Tools["id"]`). Only an element
    access the checker gives no symbol for is "not a name".
11. **Two rows at one level for one declaration** (two user rows spelled differently, `effect` `Effect.gen` and `effect/Effect` `gen`)
    can only be seen once rows are matched, so `Matched` keeps them as a problem and `stubs check` prints it ([03](03-the-design.md)
    §4: the first by (file, line) is used). Two shipped rows on one declaration are our bug: a test on the shipped fixture.

## 1. What S2 builds

`sem/stubs.rs`, the one file that knows both a row and the engine:

```rust
/// What the rows say about this program's libraries. Built once per loaded program, on first use (point 2).
pub(crate) struct Matched {
    /// (declaration node, number of `()`) → the winning row's index in `Stubs::rows()`, per level (user, shipped).
    /// Only asked "is it in", never iterated for output (rule 9).
    by_declaration: HashMap<(P<Node>, u32), Winner>,
    /// Per row, in the order of `Stubs::rows()`: matched (its declarations' file and line, sorted), idle, or broken (why).
    states: Vec<RowState>,
    /// Two rows at one level on one declaration (point 11), sorted by (file, line).
    clashes: Vec<Clash>,
    digest: [u8; 16],
}

pub(crate) enum RowRef { Written(u32), Derived(Derived) }
pub(crate) enum Derived { Identity /* class 1 */, SameParameters /* class 2 */ }
/// Why a call has no row. W2 counts these; S2's tests check them.
pub(crate) enum NoRow { NotAName, ProjectName, NoDeclaration, Class3 }

impl Sem {
    pub(crate) fn matched(&self, checker: &mut Checker, stubs: &Stubs) -> &Matched;
    /// The row that describes the call at this site: written, else derived, else why none.
    pub(crate) fn row_at(&self, checker: &mut Checker, stubs: &Stubs, call: P<Node>) -> Result<RowRef, NoRow>;
}
```

(The names are a sketch; the prompt of each step fixes them.) No engine type leaves `sem` (rule 4): a `RowRef` is an index into
`Stubs`, or a derived class; the states `stubs check` prints are owned strings and numbers.

## 2. A row → the library's declarations

For each row, once per program, as spike 2 found it can be done (the items are written into
`languages/typescript/engine/15-stubs.md` by S0, and copied here by the supervisor before the prompt):

1. `module` → a source file of the program. A module whose file is not in the program: the row is **idle**. Nothing is loaded to
   find it ([03](03-the-design.md) §3.3a).
2. the first part of `name` → an export of that file, through aliases and re-exports. Not found: **broken**.
3. each further part → a member of the namespace, interface or class found so far. Not found: **broken**.
4. a name that ends in `()` finds the **same** declarations as the name without them; the number of `()` is kept with the row.
5. every declaration of what was found (a function's every overload; for a `const`, its one declaration) goes into a map from
   (the declaration's identity, the number of `()`) to the row.

The bundled libraries (`module = "typescript:lib"`) have no module: step 1 is "the global scope", step 2 a global name.

**Step 3 widened (2026-12-09, review of step 1):** a further part is a member of a namespace (`exports`), of an interface or class
(`members`), **or a property of the declared type of a value** (`declare const toolbox: Api`, `console` of type `Console`,
`Promise.resolve` on `PromiseConstructor`). The call side finds a member by the name that is called, and for `console.log(x)` the
checker names `log` of `Console`; the row side must reach the same declaration, or such a row is broken while its calls exist.

**The identity of a declaration** is its node, `P<Node>`, kept inside `Sem` (point 1 above). (First written as (file, position) so
the map could live outside `sem`; it does not need to.)

**How the module is resolved** (spike 2, `git show d76514c:languages/typescript/spikes/s0-stubs/src/main.rs`): the module's specifier
is resolved as an import written in a file at the program's root, with the program's options; the file it resolves to is looked up
among the program's source files (`Program::get_source_file`). A specifier that resolves to no file, or to a file the program did not
load, gives **idle**.

**As built (step 1, `62611de`; reviewed 2026-12-09; 673 / 0 / 13).** `sem/stubs.rs`: `Matched { by_declaration: (P<Node>, calls) →
Winner { user, shipped }, states, clashes, digest }`, `RowState::{Matched(sorted (file, line)), Idle(why), Broken(why)}`, `Clash`;
`Sem::matched(&self, &mut Checker, &Stubs)` fills a `OnceCell` and never takes a checker. The module is resolved by
`tsrs_module::new_resolver(…).resolve_module_name` (the crate is now a direct dependency) with a host over the program's file system:
`Program::get_resolved_module_from_module_specifier` only reads imports the program already resolved and cannot find `lib/Hidden`. The
resolved file must be `program.get_source_file`, else idle. `export =` is looked through. A `typescript:lib` row is idle until step 2.
Every case of spike 2's table in scope behaves as written; deep module and main file clash on one declaration, as intended.
**Found in review, fixed in 1b:** the specifier is resolved from `<root>/index.ts` with the ESM mode. The analysis root can be above
the program (V-NOC's only `node_modules` is in `src/frontend`; which root its driver passes was not checked); resolution walks up from the containing file, never down, so a package
installed below the root would be idle. It is resolved from the program's entry file instead (the file the project was opened for),
with that file's mode where the engine gives it.

**Sized in S0** ([`engine/15-stubs.md`](../../../languages/typescript/engine/15-stubs.md), spike 2): the `[check]` of how `stubs missing`
spells a declaring file nobody imported by name (`03` §3.3a). On V-NOC 668 library sites (126 names) have no known specifier that
resolves to the declaring file, against 2,383 that do: `@tanstack/react-query` declares in `build/modern/*.d.ts`, zod in
`v4/classic/schemas.d.cts`, zustand in `esm/vanilla.d.mts`, all imported as the package. On T3's server 11,016 (75 names), almost all
`Pipeable.pipe`, an inherited member from a module the project never imports. The spike did not build the fallback (the public module
that re-exports the file); S2 must, and its test is these names.

**Where that fallback sits** (read on 2026-12-08): it is not part of matching. A row that names the public module
(`@tanstack/react-query` · `useMutation`) is found through §2 step 2's re-exports whenever the project imports that module, which it
must to call the function. The fallback is needed where the analyzer **writes** a module for a declaration: `stubs missing` (§6) and
the idle message of §5. There, first `tsrs_modulespecifiers::get_module_specifiers` (public at the pin; `Program` implements its
`ModuleSpecifierGenerationHost` and `Checker` its `CheckerShape`, `checker_program.rs:153`, `nodebuilder_types.rs:289`: the function
the declaration emitter uses); when it gives none (a file the package's `exports` does not let be imported: **read, not run**), a
module the program imported by a bare specifier of the same package whose exports reach the declaration through aliases. With
neither, the declaring file's path, marked `(no module a row can name)` (03 §3.3a; §6 point 5).

## 3. A call → its row

Changed on 2026-12-05 after spike 2 ([03](03-the-design.md) §3.2 has the measurement): **by the name that is called, not by the
resolved signature.**

1. Go down the callee through the calls written in place (and through parentheses, `!`, `as`, `satisfies`), counting them: the
   **base**, and the number of calls between the base and this site.
2. The base is an identifier, or the name of a property access (for a JSX element or a tagged template, the tag): ask the checker
   for its symbol (`get_symbol_at_location_exported`), follow an import alias (`get_aliased_symbol`), read its declarations. This is
   what `external_declarations` in `sem/resolve.rs` does for the library leaf; **one function for both**, not a second copy.
3. Look up (identity of a declaration, the count). Found: the written row.

- The sites asked are calls, JSX elements and tagged templates; never a `new` (point 8).
- A base the checker gives no symbol for (an element access with a computed key, a call result held in parentheses with something
  else): no written row, `NotAName`. An element access with a literal key is a name (point 10).
- The shared function is the first half of today's `external_declarations` (the `super` case, the symbol, the alias, the
  declarations), split out so both call it; `external_declarations` keeps its project-code test and `classify` after it.
- A base that is a name of the project (a library function kept in a `const`, taken out of an object, a parameter): no written row;
  counted. The derived class of §4 still applies, since it reads the signature.

- A declaration inside project code never has a row: a stub describes libraries only.
- The answer is cached per site for the request, as the site's targets are. **Not in S2** (decided 2026-12-09): nothing in a request
  asks yet; W2 puts the cache beside the site's targets when it reads the answer.
- A `new` asked anyway answers `NoRow::Construct` (point 8).
- **The derived class (step 4) is asked only at a call expression**, after no written row, whatever the reason (`NotDescribed`,
  `ProjectName`, `NotAName`: each has a resolved signature). Not at a JSX element or a tagged template: their first argument is a props
  object or a strings array, never the function the two classes speak of. Class 3 keeps the reason it had (`NoRow` has no `Class3`).
- Several declarations of the base (overloads, merged declarations) with different winners: the user level first, then the first row
  by (file, line). Overloads of one function carry one row, so this is the rare case of two rows on two declarations of one symbol.
- No row found: the derived class of §4.

## 4. The derived classes

One function in `sem/stubs.rs`, moved from spike A's rule ([03](03-the-design.md) §5): given the declaration a call resolved to, the
class 1, 2, R or 3. It reads the declared signature (`get_signature_from_declaration_exported`), so the types still name the
declaration's own type parameters.

- It answers for **any** declaration, a project's own wrapper too (condition C4). A written row can only be about a library.
- More than one call signature on the parameter or the return type: class 3 (spike A did not cover it; unchanged).
- Class R is not built in S2 (point 5): S0 counted it (V-NOC 372 sites, T3's server 7,247) and spike 3 drew 0 edges with it; its
  sentence waits for S3.
- The rule is spike A's, as written in [`engine/14-wrapped.md`](../../../languages/typescript/engine/14-wrapped.md) "W0 spike A"
  (the spike's code is gone; that text and its table are the specification).

A derived class is a `RowRef::Derived` (point 4), not a `Row`: its sentences are the class's two fixed ones.

## 5. `stubs check`, complete

First written as below, before S1 fixed the lines' shape:

```
$ typescript-cli stubs check . src/main.ts --stubs ./stubs
stubs/effect.toml (shipped)   41 rows:  12 matched,  29 idle,  0 broken
./stubs/acme.toml (user)       3 rows:   2 matched,   0 idle,  1 broken
  ./stubs/acme.toml:14  broken: the module "acme/tools" has no export "wrapp"
  ./stubs/acme.toml:9   matched: node_modules/acme/dist/tools.d.ts:31 (2 overloads), 17 calls in this project
```

**As S2 prints it** (the shape of S1's lines, [05](05-s1-the-format-and-the-parser.md) §6; no call counts, point 6): the file line
gains the three counts; each row gets one line in line order, for a user file always, for a shipped file only when broken (a shipped
file has many idle rows and they are not the user's to fix); a clash is a line of its own; S1's "not used by this version" lines stay.

```
stubs/react.toml (shipped): 2 rows: 2 matched, 0 idle, 0 broken
stubs/react.toml:5: memo: "arg0 -> return" read; not used by this version
stubs/react.toml:11: forwardRef: "return wraps arg0" read; not used by this version
./stubs/acme.toml: 3 rows: 1 matched, 1 idle, 1 broken
./stubs/acme.toml:4: wrap: matched: node_modules/acme/dist/tools.d.ts:31 (2 declarations)
./stubs/acme.toml:9: Svc.run: idle: the module "acme/svc" is not in this program
./stubs/acme.toml:14: wrapp: broken: the module "acme/tools" has no export "wrapp"
```

Sorted by file, then line. Exit code 0 when no user row is broken, no clash and no file has a problem; 1 otherwise, so it can run in a
project's own checks. A broken **shipped** row is printed and does not change the exit code (the user's library is another version
than the one the row was written for; ours to fix). The idle line's longer form of [03](03-the-design.md) §3.3a ("…and 212 other
files of the package are") is printed when the package has other files in the program. `stubs check` now loads the project.

**Decided for step 5 (2026-12-09, read at `14d33af`).** One report, from the project: `Project::stubs_report(&self) -> StubReport`
replaces `Stubs::report()` (D90: no second reader kept for compatibility; `stubs check` always loads the project now). Public,
`#[non_exhaustive]`, owned data only:

```rust
pub struct StubReport { pub files: Vec<StubFile>, pub clashes: Vec<StubClash> }
pub struct StubFile  { pub origin: String, pub shipped: bool, pub rows: Vec<StubRow> }          // counts are computed by the printer
pub struct StubRow   { pub line: u32, pub name: String, pub state: RowState, pub unread: Vec<Option<String>> }
pub enum   RowState  { Matched { declarations: Vec<(String, u32)> }, Idle { why: String }, Broken { why: String } }
pub struct StubClash { pub declaration: (String, u32), pub calls: u32, pub rows: Vec<(String, u32)> }  // the first is used
```

`unread` keeps S1's meaning (`None`: a row with no sentence). The idle `why` gains the long form of [03](03-the-design.md) §3.3a when
the row's `package` has other files in the program (files under a `node_modules/<package>/` folder; not for `typescript:lib`). A clash
line is printed at the line of each row after the first: `<origin>:<line>: <name>: clashes with <origin>:<line> on <file>:<line>; that
row is used`. Exit code as above.

**As built (step 5, `b0c598f`; reviewed 2026-12-10; 698 / 0 / 13).** As decided, with the public enum named `StubState` (the
crate-private `RowState` keeps its name) and the types in `stubs/report.rs`. `stubs check` opens the project; a project that does not
open prints `<file>: <why>` on stderr and exits 1, as `calls` does. The S1 CLI tests now open `scenarios/two-callers/typescript`
(their old `. x.ts` no longer opens). The long idle form is given for every idle reason. A bundled declaration prints as the engine
spells it (`bundled:///libs/lib.es5.d.ts:1169`): an engine bump may move those lines in the snapshot. **Fixed in 5b:** the count also
takes `node_modules/@types/<package>/` (`@types/scope__name` for `@scope/name`), where most packages' declarations are; "1 other file
… is"; no reference to this plan in the message (a user has no `03`); `StubClash` says whether it is a clash of shipped rows, and a
shipped clash is printed and does not change the exit code, as a broken shipped row.

## 6. `stubs missing`

For a user who wants to know what to write. It lists the declarations outside the project that have **no row and class 3**, and where
a call of them is given a project function or class (spike 1's flags F and N) or has its value called or read as an object (C and M).
Most sites first:

```
$ typescript-cli stubs missing . src/main.ts
 sites  given a function  value used  library function
   212        212              0      zustand: create()            (node_modules/zustand/react.d.ts:12)
    33         33             33      @tanstack/react-query: useMutation
```

It reads the whole program's project files, so it is a command, never part of a request. The module of each line is written as §2's
"Where that fallback sits" says; spike 1's flags are read at the site by syntax, as `engine/15-stubs.md` "Spike 1" defines them.

**Decided for step 6 (2026-12-10, read at `b0c598f`).**

1. **The sites** are the call expressions of the program's project code (`is_project_code`, D33), tests included: a library a test
   calls is a library the user may want a row for. Not JSX, not tagged templates, not `new`: the classes exist only at a call.
2. **A site counts** when `row_at`'s first half finds a library declaration (not project code, not `NoDeclaration`), there is no
   written row at any level (a row with no sentence counts as a row), and the derived class is 3. Grouped by (the declaration chosen
   as `row_at` chooses, the number of `()`).
3. **The flags, by syntax at the site** (spike 1): F, an argument is a function or class written in place; N, an argument is a name
   whose declaration is a project function or class, or a `const` holding an arrow, a function, a class or a call with a function
   argument; C, the call is itself the callee of a call; M, the call is the object of a property access. A group is printed when its
   F or N count or its C or M count is above 0. "given a function" = sites with F or N; "value used" = sites with C or M.
4. **The name printed is a row's name**: the export path from the module (`create`, `Svc.of`), then one `()` per call counted. The
   test that holds it: for every printed line, a row made from its module and name is matched by `Sem::matched` to the group's
   declaration (one copy of the rule, checked against the other).
5. **The module printed**: a bundled declaration is `typescript:lib`. Otherwise `get_module_specifiers` for the declaring file's
   module symbol, from the entry file; with none, a module the program imports by a bare specifier of the same package whose exports
   reach the declaration through aliases; with neither, the declaring file's path and the mark `(no module a row can name)`
   (was `(through a re-export)`, changed at the step 6 review: the fixture's `Thing.run` is re-exported by nothing).
6. **Public**: `Project::stubs_missing(&self) -> Vec<MissingStub>` (`#[non_exhaustive]`, owned: module, name, declaration
   (file, line), sites, given_function, value_used, no_module). Sorted by sites (most first), then module, then name.
7. Output as the block above, one line per group, declaration in parentheses. Exit 0 (it reports; nothing is wrong).

**As built (step 6, `2d493bf`, reviewed 2026-12-10).** `sem/missing.rs`. The site test is `row_at(site) == Err(NotDescribed)`, and
the declarations and `()` count come from `library_base`, the first half of `row_at` split out: one copy of the rule. The name is
`declared_name` (moved out of `classify` in `resolve.rs`, so an `External` edge and a printed line name a declaration one way). The
module: `get_module_specifiers` from the entry file (relative answers dropped), then the project's bare imports of the same package;
a candidate is kept only when `declarations_of` (what `Sem::matched` runs) finds the declaration through it, so a printed module is
one a row would match by construction. `tsrs_modulespecifiers` is now a direct dependency (same rev as `tsrs_compiler`'s, one lock
line; its preferences and options take their defaults).

The `[check]` of 03 §3.3a, answered: `get_module_specifiers` answers for every file, but for a file the package's `exports` hides it
answers a **relative path** (`["../node_modules/pkg/internal/impl"]`), not a name a row can use; for a package's main file it answers
the bare name (`["pkg"]`). So the re-export fallback is what finds `pkg` for `hidden`.

**A bug the agreement test found:** `declarations_of` did not look through an alias for a one-part name, so a row on a function its
module only re-exports (`export { hidden } from "./internal/impl"`) matched the export specifier, never the function, and no call
of it found the row. Fixed in the same commit (`resolve_alias` before merging); no earlier test moved. A `row_at` test of it is in 6b.

The fixture `tests/fixtures/stubs/missing` (snapshot `typescript-cli/tests/snapshots/stubs/missing.stdout`): `configure` (F, 2 sites),
`register` (N), `build` (C), `open` (M), `Svc.of`, `hidden` (module `pkg` by the fallback), `make` (M), `Thing.run` (an interface no
module exports: the path); absent `written` (row), `ident` (class 1), `datum` (data only). 704 / 0 / 13.

**6b (from the review):** the mark becomes `(no module a row can name)` and the field `no_module` (point 5); a `row_at` test of a row
on a re-exported function.
Accepted `dd9233f` (705 / 0 / 13).

**Run on two projects (step 7, supervisor, 2026-12-10, release binary of `dd9233f`).**

| | V-NOC frontend (`src/main.tsx`) | T3 Code server (`src/bin.ts`, Effect linked) |
|---|---|---|
| `stubs check`, no rows (`--no-shipped-stubs`) | 0.21 s, 109 MB | 0.40 s, 454 MB |
| `stubs check`, the shipped rows | 0.07 s, 111 MB (react: 2 matched) | 0.19 s, 458 MB (react: 2 idle) |
| `stubs missing` | 0.37 s, 145 MB: 98 lines, 13 with no module | 9.9 s, 1.40 GB: 1,023 lines (145,521 sites), 438 with no module (9,402 sites) |

Matching costs nothing measurable: with the shipped rows it is under the run-to-run noise of opening the project (the first run of
each pair was the cold one). `stubs missing` is the checker resolving every call of the project: 9.9 s on T3 is a command's cost,
never a request's (§6).

**What the lines with no module are** (read line by line on V-NOC, counted by folder on T3):

| Cause | Examples | Count |
|---|---|---|
| the name is the declaration's, not the export's: an `export =` namespace | V-NOC `React.useState`, `React.useEffect` (row: `react` · `useState`) | V-NOC 6 |
| the same: a renamed export | V-NOC `globalExpect` (exported as `expect`); T3 `_await`, `catch_` (Effect's `await`, `catch`) | T3 ~21 (`effect`) |
| declared in one package, re-exported by another the project imports | V-NOC `QueryClient.setQueryData` (query-core, imported as `@tanstack/react-query`), `beforeEach` (`@vitest/runner` via `vitest`) | V-NOC 5 |
| a workspace package of the monorepo (files outside `node_modules`, so no package) | T3 `packages/provider-core`, `packages/shared`, … | T3 ~280 |
| `declare module "fs"` in `@types/node` | T3 `readFileSync` | part of T3's 137 `@types/node` |
| a global a package declares (no row can name it: rows find globals only in `typescript:lib`) | T3 `process.cwd`, `Buffer.from` | the rest of `@types/node` |
| a member of a type no module exports | V-NOC `handleSubmit` (a property of `useForm()`'s result), immer's `setState` | V-NOC 2 |

The first four are fixed in 6c (below); the last two are right. One more line is right but not pleasant: V-NOC
`@hookform/resolvers/zod/dist/zod.js: zodResolver` is what `get_module_specifiers` answered for the declaring file; a row naming it
matches (the agreement rule), and it follows 03 §3.3a (the declaring module), so it stays.

**Noted, not changed:** "value used" counts a member read of any result, so `String.trim` (V-NOC 63 sites, 8 used) is listed though
no row about it changes a graph. Whether to count C and M only for a result that holds a function is a question for S3's `--used`,
where the counts are read.

**6c (decided 2026-12-10).** One rule for the printed (module, name), tried in order, the first pair that `declarations_of` matches to
the declaration wins (the agreement rule stays the test):
1. modules: `get_module_specifiers` (non-relative); then, for a declaration inside `declare module "x"`, `x`; then the project's bare
   imports of the same package; then **every other bare import of the project**, sorted (a package that re-exports another's
   function, a workspace package);
2. names, for each module: the declared name; then that name with its leading parts dropped one at a time (`React.useState` →
   `useState`); then each export of the module whose aliased symbol is the declaration's outermost symbol, spelled by the export's
   name and the rest (`_await` → `await`).
`declared_name` itself (the `External` edge's name) does not change.

**6c as built (`bc05c2b`, reviewed 2026-12-10).** As decided, plus two changes the coder made and I accept: a row's `module` may name
an **ambient module** (`declare module "fs"`): `Sem::module_named` asks `try_find_ambient_module_exported` before `find_module`, for
matching too, so a row on `fs` now matches where it was idle; and specifiers through a nested `node_modules/` are dropped (not a name
anyone imports). `exports_of_module` is the one reading of a module's names (`export =` included). 705 / 0 / 13.

Rerun (release binary of `bc05c2b`):

| | V-NOC | T3 server |
|---|---|---|
| `stubs missing` | 98 lines, **2** with no module (was 13), 160 MB | 1,023 lines, **74** with no module (was 438); 11.6 s; **3.0 GB** peak (was 1.4 GB), instructions +57% |

The two left on V-NOC are right (`handleSubmit`, immer's `setState`: members of types no module exports); on T3 the ones read are
the same kind (properties of an Effect service's shape, `ChildProcessSpawner.spawn`) or `@types/node` globals. React's hooks now
print `react: useState`, vitest's `vitest: expect`, the query-core methods `@tanstack/react-query: QueryClient.setQueryData`, and
`@types/node` gives `fs: readFileSync`, `node:sqlite: DatabaseSync.prepare`.

Two faults, fixed in 6d:
1. **A chunk's alias wins over the public name.** V-NOC's `beforeEach` prints `@vitest/runner/dist/tasks.d-C7UxawJ9.js: l`: the export
   walk of the first module (the chunk `get_module_specifiers` named) found `export { beforeEach as l }` before a later module was
   tried with the plain name. The order becomes: the cheap names (declared, leading parts dropped) over **all** modules first, then
   the export walk over all modules.
2. **Memory.** The search more than doubles T3's peak. Not yet known which part holds it (not checked); 6d measures it, builds each
   module's export index once per run instead of once per group, and aims at T3 within 1.6 GB.
Nit: `module_named` maps `find_module`'s `Ok(None)` to `Bundled`, an arm that cannot happen (only `typescript:lib` gives `None`, and it is
handled first); `find_module` stops returning an `Option`.

**6d as built (`4260788`, reviewed 2026-12-10).** Pass 1: every module with the cheap names; pass 2: every module with the export walk,
for the outermost part only. `Indexed`: per module, each export's merged, alias-resolved symbol → its export names (sorted), built once
per run in a cache `stubs_missing` makes; pass 1 asks `declarations_of` only for a name the index says the module exports, and
`declarations_of` still checks every answer. `find_module` returns the file without an `Option`. Fixture `pkgc` (`b2` exported by a
chunk as `l` and by the main module as `b2`) → `pkgc: b2`. 705 / 0 / 13.

What held the memory (the coder's measure, temporary counters): not the export walk (6c with it off: 3.22 GB) but the number of
`declarations_of` probes (loop skipped: 1.28 GB), about 24 KB each, which allocation inside a probe keeps it not found. On T3:
`declarations_of` calls 70,946 → 884; exports iterated 802,986 → 11,482 (471 module indexes).

Rerun by the supervisor (release binaries of `bc05c2b` and `4260788`, one after the other):

| | 6c | 6d |
|---|---|---|
| T3 server | 12.0 s, 3.01 GB, 117.7 G instructions | **7.2 s, 1.30 GB**, 72.1 G instructions; output identical (0 diff lines) |
| V-NOC | 5.35 G instructions, 158 MB | 4.46 G, 153 MB; one line changed: `@vitest/runner/dist/tasks.d-C7UxawJ9.js: l` → **`vitest: beforeEach`** |

T3's 7.2 s is below 6b's 9.9 s though 6b searched less: those runs were hours apart on a machine with 5 GB free then and 11 GB now
(why it differs: not checked), so only the 6c/6d pair, run back to back, is a comparison. Lines with no module: V-NOC 2, T3 74, all read as right (§6 "6c as built"). One line kept though it is not a
name a user writes: V-NOC `@hookform/resolvers/zod/dist/zod.js: zodResolver` (what `get_module_specifiers` answers; a row naming it
matches). **Accepted.**

**Step 7 (supervisor, 2026-12-10).** Times: `stubs check` with and without the shipped rows differs by less than the noise (V-NOC
0.07 / 0.21 s, T3 0.19 / 0.40 s, the first run cold): matching two rows is not measurable, and a program with no row request pays
nothing (point 2). Matching many rows is S0's 29 ms for 100 rows on T3. `stubs missing`: above. Engine items into
[`engine/15-stubs.md`](../../../languages/typescript/engine/15-stubs.md) "S2"; both commands into the user's guide. **S2 closed.**

## 7. Fixtures and tests

A fixture project `tests/fixtures/stubs/match/` with a fake package `lib` (and `@types/react`) under `node_modules/`, holding every
case of spike 2's table ([04](04-s0-measure-and-spikes.md) §4), and a user stub file beside it. The spike's own fixture is the
starting point: `git show d76514c:languages/typescript/spikes/s0-stubs/fixture/…` (`node_modules/lib/*.d.ts`, `src/r01`–`r16`), taken
only as far as a test needs it.

| Test | Shows |
|---|---|
| each case of spike 2's table | matched, idle or broken, as the table says |
| the four import spellings of one function | one row, four sites |
| a curried row | matched at the second call, not at the first; not matched when the first call is kept in a name |
| two exports declared with one type | a call of one is matched by its own row only |
| a library function taken out of an object, then called | no written row; counted; its derived class is still found |
| user over shipped over derived, on one function | the user's row is the answer; without it the shipped one; without both the class |
| two user rows for one function | a problem; the first by (file, line) is used |
| a project wrapper `function mine<T>(f: T): T` | class 1, and no written row can name it |
| the classes | spike A's table, as a test (no class R: point 5) |
| a `new` of a function's declaration | no row (point 8) |
| two user rows, two spellings, one declaration | a clash in `Matched`, the first by (file, line) wins |
| a `[[type]]` row | matched, idle or broken; never returned by `row_at` |
| `stubs check` and `stubs missing` on the fixture | their output, snapshotted |
| the whole suite | unchanged: nothing asks `row_at` yet |
| time | `match_stubs` on V-NOC and on T3 with Effect linked (the supervisor): written down. It runs once per loaded program |

## 8. Steps

| # | Do | Proof |
|---|---|---|
| 1 | `Sem::matched`: §2 steps 1 to 3 and 5, the three states, clashes, `[[type]]` rows; the cell of point 2 | spike 2's table as tests. **Accepted `62611de`** |
| 1b | resolve from the entry file (review of step 1) | a root above the program's `node_modules`: matched. **Accepted `9d711a8`** (failed first, as predicted; mode from `Program::get_default_resolution_mode_for_file`) |
| 2 | the bundled libraries; members through a value's declared type (§2 step 3 widened). Curried rows need nothing more here: the count is in the key (step 1); a call of one is step 3 | their fixtures. **Accepted `081a81d`**: globals by `get_global_symbol_exported(name, SymbolFlags::All, None)`; a variable's or property's member by `get_type_of_symbol_exported` + `get_property_of_type_exported`; a test that each matched row holds a declaration its calls' callee symbol reaches. `console` is a DOM global: the `match` fixture's `lib` gained `DOM` |
| 3 | `row_at`: the base of the call (the split of `external_declarations`), the lookup by name, the precedence | the import spellings; user over shipped **Accepted `b906310`** (+ `0ef74a2`, debug profile): `symbol_of_callee(checker, callee) -> Option<P<Symbol>>` in `sem/resolve.rs`, shared with `external_declarations` (no snapshot moved); `NoRow::{NotASite, Construct, NotAName, NoDeclaration, ProjectName, NotDescribed}`; for `Tools["id"]` the checker names the property at the string literal, so a literal key is asked there and any other key is `NotAName` without asking. **Fixed in 3b:** several declarations were ordered by the declaration's (file, line), which counts the lines of the `.d.ts` once per site; ordered instead by the row's own (file, line) (`Row::origin`), no text read |
| 4 | the derived classes, in `sem/stubs.rs` | spike A's table. **Accepted `14d33af`** (+ 3b `5b4f72e`: among declarations by `Row::origin`, no text read; a test of two winners on one symbol cannot be built, since a row finds every declaration of a merged symbol). `derived_class` is spike A's rule word for word; `Derived::sentence()` builds the two sentences from the model types. A library function held in a project name (`const k = keep("y"); k(f)`) and a project wrapper (`mine(f)`) now answer their class, as §3 says; 692 / 0 / 13 |
| 5 | `stubs check` complete (loads the project) | its snapshot on the fixture. **Accepted `b0c598f`** + 5b `cc7e102` (`@types/<package>` counted, singular wording, no plan reference, `StubClash.shipped`: a shipped clash does not change the exit code; that exit rule has no test, the CLI crate cannot build a `StubClash`) |
| 6 | `stubs missing`, with the module spelling of §2 | its snapshot; the `?` names of V-NOC (supervisor). **Accepted `2d493bf`** + 6b `dd9233f` (see §6 "As built"); 6c `bc05c2b`, 6d `4260788` |
| 7 | (supervisor) the engine items into `engine/15-stubs.md`; the commands into `docs/stubs.md`; the time on the two projects | **Done 2026-12-10** (§6 "Step 7") |

Next: [07 step W2](07-w2-links-by-name.md)
