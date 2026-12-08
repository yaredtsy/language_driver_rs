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

**Depends on:** S1, and S0's spike 2 (which engine items resolve a module and list its exports). **Changes no graph.** After S2 the
analyzer can say, for any call into a library, which row describes it. Nothing uses the answer until W2.

## 1. What S2 builds

`sem/stubs.rs`, the one file that knows both a row and the engine:

```rust
/// What the rows say about this program's libraries. Built once per loaded program.
pub(crate) struct Matched { /* a row's index per declaration; the state of every row */ }

impl Sem {
    pub(crate) fn match_stubs(&self, stubs: &Stubs) -> Matched;
    /// The row that describes the call at this site, written or derived. `None` when there is none.
    pub(crate) fn row_at(&self, checker: &mut Checker, call: Site) -> Option<RowRef>;
}
```

No engine type leaves `sem` (rule 4): a `RowRef` is an index into `Stubs`, or a derived class.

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

**The identity of a declaration** is (file, position of the node): two plain numbers, so the map holds no engine pointer and can be
kept beside the program (`01-what-tsrs-gives.md` §5: no tsrs type outlives its region). `[check]` with spike 2 that a declaration's
position is stable for the life of a loaded program.

**Sized in S0** ([`engine/15-stubs.md`](../../../languages/typescript/engine/15-stubs.md), spike 2): the `[check]` of how `stubs missing`
spells a declaring file nobody imported by name (`03` §3.3a). On V-NOC 668 library sites (126 names) have no known specifier that
resolves to the declaring file, against 2,383 that do: `@tanstack/react-query` declares in `build/modern/*.d.ts`, zod in
`v4/classic/schemas.d.cts`, zustand in `esm/vanilla.d.mts`, all imported as the package. On T3's server 11,016 (75 names), almost all
`Pipeable.pipe`, an inherited member from a module the project never imports. The spike did not build the fallback (the public module
that re-exports the file); S2 must, and its test is these names.

## 3. A call → its row

Changed on 2026-12-05 after spike 2 ([03](03-the-design.md) §3.2 has the measurement): **by the name that is called, not by the
resolved signature.**

1. Go down the callee through the calls written in place (and through parentheses, `!`, `as`, `satisfies`), counting them: the
   **base**, and the number of calls between the base and this site.
2. The base is an identifier, or the name of a property access (for a JSX element or a tagged template, the tag): ask the checker
   for its symbol (`get_symbol_at_location_exported`), follow an import alias (`get_aliased_symbol`), read its declarations. This is
   what `external_declarations` in `sem/resolve.rs` does for the library leaf; **one function for both**, not a second copy.
3. Look up (identity of a declaration, the count). Found: the written row.

- A base that is not a name (an element access, a call result held in parentheses with something else): no written row; counted.
- A base that is a name of the project (a library function kept in a `const`, taken out of an object, a parameter): no written row;
  counted. The derived class of §4 still applies, since it reads the signature.

- A declaration inside project code never has a row: a stub describes libraries only.
- The answer is cached per site for the request, as the site's targets are.
- No row found: the derived class of §4.

## 4. The derived classes

One function in `sem/stubs.rs`, moved from spike A's rule ([03](03-the-design.md) §5): given the declaration a call resolved to, the
class 1, 2, R or 3. It reads the declared signature (`get_signature_from_declaration_exported`), so the types still name the
declaration's own type parameters.

- It answers for **any** declaration, a project's own wrapper too (condition C4). A written row can only be about a library.
- More than one call signature on the parameter or the return type: class 3 (spike A did not cover it; unchanged).
- Class R is built only if S0 counted it worth it.

A derived class becomes a `Row` with `Origin::Derived` at the point of use, so everything after sees one kind of thing.

## 5. `stubs check`, complete

```
$ typescript-cli stubs check . src/main.ts --stubs ./stubs
stubs/effect.toml (shipped)   41 rows:  12 matched,  29 idle,  0 broken
./stubs/acme.toml (user)       3 rows:   2 matched,   0 idle,  1 broken
  ./stubs/acme.toml:14  broken: the module "acme/tools" has no export "wrapp"
  ./stubs/acme.toml:9   matched: node_modules/acme/dist/tools.d.ts:31 (2 overloads), 17 calls in this project
```

Sorted by file, then line. Exit code 0 when no user row is broken and no file has a problem; 1 otherwise, so it can run in a
project's own checks.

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

It reads the whole program's project files, so it is a command, never part of a request.

## 7. Fixtures and tests

A fixture project `tests/fixtures/stubs/` with a fake package `lib` under `node_modules/`, holding every case of spike 2's table
([04](04-s0-measure-and-spikes.md) §4), and a user stub file beside it.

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
| the classes | spike A's table, as a test, plus class R |
| `stubs check` and `stubs missing` on the fixture | their output, snapshotted |
| the whole suite | unchanged: nothing asks `row_at` yet |
| time | `match_stubs` on V-NOC and on T3 with Effect linked (the supervisor): written down. It runs once per loaded program |

## 8. Steps

| # | Do | Proof |
|---|---|---|
| 1 | `match_stubs`: steps 1 to 3 and 5 of §2, the three states | spike 2's table as tests |
| 2 | curried rows and the bundled libraries | their fixtures |
| 3 | `row_at`: the base of the call, the lookup by name, the precedence | the import spellings; user over shipped |
| 4 | the derived classes, in `sem/stubs.rs` | spike A's table |
| 5 | `stubs check` complete; `stubs missing` | the two snapshots |
| 6 | (supervisor) the engine items into `engine/15-stubs.md`; the commands into `docs/stubs.md`; the time on the two projects | reviewed |

Next: [07 step W2](07-w2-links-by-name.md)
