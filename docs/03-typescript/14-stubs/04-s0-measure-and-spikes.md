# 03.14.4 Step S0: measure, and five spikes

```
S0  (no shipped code changes)
├── 1. what S0 answers, and who does what
├── 2. the projects ────────────── and how T3 Code gets real Effect types without an install
├── 3. spike 1: the census ─────── which library functions the code calls, and how
├── 4. spike 2: a row finds its function ── module + name → declaration, and back from a call
├── 5. spike 3: the words ──────── the rows of the real top of the list, written by hand
├── 6. spike 4: keys ───────────── where a key is bound; what `yield* Key` is to the checker
├── 7. spike 5: the ground ─────── today's open sites, sorted by condition
├── 8. where the answers are written
└── 9. when S0 is done, and what each answer decides
```

## 1. What S0 answers, and who does what

| | Question | Decides | Who |
|---|---|---|---|
| 1 | Which library functions does real code call with a project function, or call the result of? How many are answered by their types alone? | which rows to ship; whether the derived source carries the weight [01](01-the-idea.md) §3 says it does | the coder builds the census; the supervisor runs it on V-NOC and reads it |
| 2 | Can a row (`module`, `name`) be resolved to the library's declarations at our pin of tsrs, and a call matched to it, whatever the import looks like? | S2. If no: the plan stops here and comes back to the owner | the coder |
| 3 | Do the words of [03](03-the-design.md) §2 write the rows that question 1 puts at the top? Which rows need a word that is missing? | the format, before it is fixed (Q-ST2) | **the supervisor**, with the census in hand; a missing word goes to the owner for Fable |
| 4 | Where is a key bound: in its own file, elsewhere, in tests? Can the checker tell `yield* Key` from `yield* program`? | Q-ST1; the design of S4 | the coder builds; the supervisor reads |
| 5 | Of today's open sites, how many fall under each condition of [02](02-the-conditions.md)? | the order of S3 and S4, and whether each is worth building | the coder builds; the supervisor fills [02](02-the-conditions.md) §9 |

**W1's tag does not wait for S0**, and S0 touches no shipped code: it can run now.

> **Spike**: a small throwaway program that answers one question about the engine. It lives in `languages/typescript/spikes/` as its own
> tiny workspace and is deleted when its answer is written down (`CLAUDE.md`, "How to work here").

**One workspace, one program.** `languages/typescript/spikes/s0-stubs/`, on the same tsrs pin as `languages/typescript/Cargo.toml`, with
one binary and a subcommand per spike (`census`, `resolve`, `keys`, `ground`), so the engine is built once. The loading code and the
class rule of W0's spike A are in git at `64f04c3` (`languages/typescript/spikes/w0-wrapper-declaration/`): start from them.

## 2. The projects

| Project | Where | Has real types of | Who runs |
|---|---|---|---|
| the fixture | inside the spike folder: one file per row of the tables below, with a fake package under `node_modules/` | what the fixture declares | the coder |
| the Effect probe | `corpus/effect-probe` (60 lines, `effect` 4.2.0 installed) | Effect | the coder |
| **T3 Code with Effect linked** | a second checkout, §2.1 | Effect only | the coder |
| V-NOC's frontend | the owner's machine; the coder cannot see it | React, zustand, react-query | the supervisor, with the coder's release binary |

`corpus/` is `~/Documents/Programing/rust/corpus/`. Everything in it is read-only except what §2.1 makes.

### 2.1 T3 Code with Effect linked

T3 Code is cloned without its dependencies (an install does not fit on this disk), so until now every T3 number was syntax. Found on
2026-12-05: **T3 pins `effect: 4.2.0`** (`pnpm-workspace.yaml`, line 72), the exact version the probe already has installed. So:

```sh
cd ~/Documents/Programing/rust/corpus
git -C t3code worktree add ../t3code-effect 450925de        # a second checkout; the first stays as it is
mkdir t3code-effect/node_modules
ln -s ../../effect-probe/node_modules/effect t3code-effect/node_modules/effect
```

- `df -h` first: the checkout is a few hundred MB, and the machine has about 6 GB free.
- T3's own workspace packages (`@t3tools/…`) are folders of the repository. Whether their imports resolve with no `node_modules` link
  is not known. **Report: of the import statements of `apps/server`, how many resolve to a file, by package.** If the workspace's own
  packages do not resolve, link each into `node_modules/@t3tools/` and report whether the analyzer then sees them as project code or
  as a package (it decides by the path, `package_in_node_modules`).
- Everything else (`react`, `@effect/platform-node`, …) stays missing. That is condition C24, and its size is one of S0's numbers.
- Analysis root: the folder with `apps/server/tsconfig.json`. Say which root and which file list the run used.

This is a measure, not a build: errors from the missing packages are expected and are counted, not fixed.

## 3. Spike 1: the census

**Question.** Which declarations outside the project does the code call, how often, and in what shape?

**Program** (`census <dir>`). For every call, `new`, JSX element and tagged template in a project file that is not a test: take the
checker's resolved signature and its declaration. If the declaration is outside project code, print one line (tab-separated, to a file):

| Column | Is |
|---|---|
| site | `file:line` |
| callee | the callee's text, as written |
| package | from the declaration's path: what follows the last `node_modules/`; `@types/x` is `x`; the bundled libraries are `typescript:lib` (the analyzer's rule, `sem/mod.rs` `package_of`) |
| file | the declaration's file, inside the package |
| name | the **exported** declaration the signature belongs to, with the namespaces and interfaces around it: `gen`, `Service.of`, `React.useCallback`. Climb from the signature's node through type literals, call signatures and function types to the variable, function, method or property that is exported |
| depth | 0 for a call of the export itself; 1 for a call of what it returned (`fn("x")(f)`); and so on |
| class | 1, 2, R or 3 by [03](03-the-design.md) §5 |
| flags | any of: **F** an argument is a function written in place · **N** an argument is a name of a project function, class or wrapped def · **O** an argument is an object literal · **H** the call is the initializer of a `const` or a property · **C** its value is called · **M** a member of its value is read (C and M are read at the site, by syntax: a value held by a name and used later is not followed; H marks the holding) · **Y** it is under `yield*` or `await` · **P** it is an argument of another call |

and a line `no-declaration` with the callee's text for a call whose signature has none.

Then the summary, sorted by sites: one line per (package, file, name, depth) with its sites, its class, and how many sites carry each
flag; and totals per package.

**Fixture rows** (the wrappers declared in a fake package `lib`):

| Row | Expect |
|---|---|
| `import * as L from "lib"; L.id(f)` · `import { id } from "lib"; id(f)` · `import { id as same } from "lib"; same(f)` · `import { ns } from "lib"; ns.id(f)` (a namespace re-export) | four sites, **one** summary line |
| `id<T>(f: T): T` | class 1 |
| `keep(name)(f)` with `(f: (...a: A) => void) => (...a: A) => void` | depth 1, class 2 |
| `memoize<T>(make: () => T, deps: unknown[]): T` | class R |
| `program(f: () => Generator<unknown, A>): Program<A>` | class 3 |
| an overloaded export, called through its second overload | one summary line, both overloads' sites in it |
| a method of an interface: `svc.of(x)` | name `Svc.of` |
| a default export, and a CommonJS `export =` with a namespace (the shape of `@types/react`) | named, one line each |
| a global of the bundled libraries: `JSON.stringify(o)`, `xs.map(f)` | package `typescript:lib`, names `JSON.stringify`, `Array.map` |

**Answers to write down.** The engine items, by name. Per project: the top 40 lines of the summary; how many sites and how many
different declarations in all; how many are class 1, 2, R, 3; how many sites have flag F or N (a project function goes in) and how many
have C or M (the value is used as a function or an object); `no-declaration` by count. Time and peak memory of the run.

## 4. Spike 2: a row finds its function

**Question.** Given `module` and `name` as a stub writes them, can we get the set of declarations of [03](03-the-design.md) §3.2, and is
the declaration a call resolves to found in it?

**Program** (`resolve <dir> <list>`). The list has one `module name` pair per line. For each pair print: the file the module resolves
to, the declarations found (file, line, kind of node), and the number of call sites of the project that match them. Then, the other
way round, every call site whose declaration is outside the project and matches **no** pair of the list (count only).

**Cases the fixture must hold:**

| Case | Pair | Must find |
|---|---|---|
| a deep module the project imports | `lib/Tools` `id` | the declaration; sites through every spelling of §3's first row |
| the same function through the package's main file | `lib` `Tools.id` | the **same** declaration as the row above |
| a module that **no** project file imports, but whose file is in the program through a re-export | `lib/Tools` when the project writes only `from "lib"` | the declaration |
| a module that is not in the program at all | `lib/Unused` `x` | "idle", not an error |
| a name the module does not have | `lib/Tools` `nope` | "broken" |
| an overloaded function | | every overload |
| a member of an interface, and of a class | `lib` `Svc.of` | the method signature |
| the second call of a curried export | `lib/Tools` `keep()` | the call signature inside the return type; matched at `keep(name)(f)` and not at `keep(name)` |
| the shape of `@types/react` (`export = React; declare namespace React`) | `react` `useCallback` | found, when the project writes `React.useCallback` and when it writes `useCallback` |
| a global | `typescript:lib` `JSON.stringify` | found with no import at all |
| a `[[type]]` target | `lib` `Key` | the interface's declaration; and for an expression of the project, "its type is, or extends, this declaration": yes or no |

**Answers to write down.** The engine items used, by name and file, and for each whether it is public at the pin. Which cases work.
For one that does not: what is missing, and whether another route exists. The time to resolve 100 pairs; the time per call to look one
declaration up. **Stop and report, instead of working around it, if a needed item is not public.**

### 4.1 Added on 2026-12-05, after sitting 1: the call side, by name

Sitting 1 answered the row side: all eleven cases, public items only. It also showed that the call side as first written (climb from
the resolved signature) fails on Effect's real types, and that the second route the coder added lets two exports of one type claim the
same calls ([03](03-the-design.md) §3.2 has the numbers). The rule is now "by the name that is called". **It is not run.** One more
sitting (1c) runs it:

**`resolve` prints a third count per pair, "by the name"**: sites where the base of the callee (03 §3.2 step 1) is a name whose
declaration, through aliases, is one of the pair's declarations, and the number of calls written after the base equals the pair's
`()`. Then:

- every pair where the three counts differ, with up to 5 sites of each difference;
- every site that two pairs of the list both match, per route (expected: `fnUntraced` and `fnUntracedEager` under "signatures", none
  under "by the name").

**The fixture gets these cases** (expectations written by hand first, as before):

| Case | Must give, by the name |
|---|---|
| two exports declared with one type: `export declare const a: T; export declare const b: T`, and the project calls only `a` | row `a` matches; row `b` matches nothing |
| the four import spellings of §3.1, and a re-export under another name (`export { id as same } from "./Tools"`) | one declaration; every spelling matched |
| a function taken out of an object: `const { id } = Tools; id(f)` | no pair; counted as "held"; its class by the signature still printed |
| a curried function kept in a name: `const k = keep("x"); k(f)` | `keep` matches the first call; `keep()` matches nothing; counted as "held" |
| a function with two forms, both called in place: `two("n")(f)` and `two(f)(x)` | both match `two()`: printed with the signature line of the call before, so the forms can be told apart and counted |
| a member of what a library call returned: `make().run()` | the pair `lib Made.run` (the member's own declaration), with 0 `()` |
| an element access called in place: `Tools["id"]` with the argument `f` | what the checker gives; "no name" is an answer |

**The census gets two columns**: `base` (what the base of the callee names: a library declaration, printed as the row would be spelled
with its declaring module; a project name; or nothing), and `sig` (the line of the resolved signature's declaration). And in the
summary, per library name: its sites per number of `()`, and under each the signature declarations used, with counts. That table is
"how many forms does a name have", the number Q-ST2 needs for the question of overloads.

**Numbers to hold it against** (T3's server, the binary of `2ac2469`, by the signatures): `fn` 3,755 first calls (3,728 with a name,
27 with the body), `fn()` 3,728, `fnUntraced` 838, `gen` 2,120, `map` 1,667, `flatMap` 1,423, `mapError` 2,109. By the name,
`fnUntracedEager` must be 0. A name that comes out lower by the name than by the signatures is not an error: its missing sites are
the "held" ones, and their list is the answer.

**Back to this plan's author if** the checker gives no declaration for the name in `Effect.fn` (a member of a module re-exported as a
namespace) or in the `@types/react` shape, or the fixture's first row fails.

## 5. Spike 3: the words

**Not a program.** With spike 1's summaries in hand, the supervisor writes, in a scratch file kept with the hand-off notes, the stub
rows for:

- the 30 library functions with the most sites that have flag F, N, C or M, on T3's server, T3's web app and V-NOC (so up to 90,
  with repeats);
- every example named in [02](02-the-conditions.md), C1 to C20.

and gives each one verdict:

| Verdict | Means |
|---|---|
| **derived** | class 1, 2 or R: no row needed |
| **written** | the row is written in v0's words. The row is kept: it is the draft of the shipped file |
| **needs a word** | say which, with the row as it would be written if the word existed |
| **nothing to say** | the function does nothing with a project value that matters to a call (`Schema.Struct`, `Option.isSome`) |
| **never** | conditions C21 to C24 |

**Answers to write down.** The count of each verdict, per project, weighted by sites. Every "needs a word" with its row. The supervisor
does not invent a word: the list goes to the owner, for Fable, with the counts. **The format is fixed only after that** (Q-ST2).

## 6. Spike 4: keys

**Question A: where is a key bound?** A text script gave the sizes of [02](02-the-conditions.md) C13 (kept with the hand-off notes as
`svc_home.py`). The spike redoes it with the checker on T3 with Effect linked, where "the same key" is the same declaration and not
the same word.

**Program** (`keys <dir>`). A candidate key is a class of the project whose `extends` clause resolves into a declaration outside the
project, or a `const` whose initializer is a call that does. A candidate bind is a call in a project file that resolves to a
declaration outside the project and has the key's name among its arguments. Print the key, and per bind: the file, whether it is the key's own file, whether it is a test file, the bind's callee (by declaration), and **the shape of the
value bound**:

| Shape | Example |
|---|---|
| a name of a wrapped def | `Layer.effect(Analytics, make)` |
| a call written in place | `Layer.effect(Analytics, Effect.gen(function* () {…}))` |
| an object literal | `Layer.succeed(Analytics, { record })` |
| a function written in place | `Layer.sync(Analytics, () => ({ record }))` |
| a chain | `Layer.effect(Analytics, make.pipe(…))` |
| a call of a project function | `Layer.effect(Analytics, makeAnalytics(config))` |
| anything else | |

**Question B: what is `yield* Key` to the checker?** At `const a = yield* Analytics` and at `const v = yield* someProgram`: the type of
the operand, the declaration `yield*` goes through (`[Symbol.iterator]`), and whether the two differ in a way a `[[type]]` row can
name. Also `Analytics.of({ record })`: the declaration it resolves to.

**Answers to write down.** Per project: the keys; with a bind in the key's own file; with a bind only elsewhere; with none; with a bind
in a test. The binds by callee and by shape of the value. For B: the two declarations and the two types, as the checker prints them,
and one sentence: can a `[[type]]` row be matched, and by what.

### 6.1 Added on 2026-12-06: does a read end at a def?

Spike 4 printed the shape of the **value** a key is bound to (T3's server: an object literal 2,487 times, the name of a wrapped def
282). It did not look at the **members** of that object, and a call `analytics.record(x)` ends at a member. The first row of spike 3
showed why that matters: where the member is not a def, a row followed to its end draws nothing ([02](02-the-conditions.md) §1).

One more sitting of the `keys` program (2c), on T3's server and on the Effect probe:

- For every bind outside a test whose value is, or returns, an object literal (through `Key.of({…})`, `return {…}` of the function
  given to the bind, `Layer.succeed(Key, {…})`): one line per member, with **what the member is**:
  `name of a def` (a shorthand `record`, or `record: record`) · `def by D21 or D76` (cannot happen in an argument literal: print it if it does) ·
  `arrow in place` · `wrapped function in place` (`run: Effect.fn("x")(function* () {…})`) · `method` (`run() {…}`, a def by the engine's
  rule) · `other` (data, a call, a spread: print the kind).
- For every key-read site of the ground (`ground`'s origin `key-read`, 3,708 on T3's server): the member that is called, and the kind
  of that member in the bind of the key's own file (Q-ST1's rule (a)). `no such member` and `no bind in the own file` are answers.
- Totals: key-read sites by the kind of member they end at. **The count that ends at `name of a def` or `method` is what S4 can draw
  today.** The rest waits for Q-ST5.

The same for V-NOC needs no program: every store is written one way (the supervisor's hand trial).

## 7. Spike 5: the ground

**Question.** Of the sites that are open today, how many would each condition close?

**Program** (`ground <dir>`). For every call and member call in a project file that is not a test, where the resolved signature has no
declaration, or its declaration has no body (a signature of an interface or a type literal, a function type), print one line: the site,
the callee's text, and **where the callee's leftmost name comes from**:

| Origin | The name is | Belongs to |
|---|---|---|
| `wrapped` | a `const` that holds a wrapped def (W1's shape), called directly | C1 to C4: print the wrapper's declaration and its class |
| `key-read` | a variable whose initializer is `yield*` or `await` of a **name** that is a candidate key of spike 4 | C11 |
| `lib-result` | a variable (or a name taken out of one by a pattern) whose initializer is a call, possibly under `yield*` or `await`, that resolves outside the project | C5, C6, C8, C15, C16, C21: print that declaration, as spike 1 names it |
| `project-result` | the same, and the call resolves to a project function | not a stub: TC6 |
| `parameter` | a parameter, or a name taken out of one | not a stub: the layer's contexts |
| `this` | `this` | not a stub: TC5 |
| `other` | anything else | read by a person |

It is the analyzer's `FunctionOrigin` (`sem/resolve.rs`), cut finer. The spike is a second program, so its totals will not be the
analyzer's to the site.

**The supervisor then:** runs the built CLI on the same project and reads its counters (`function_typed_value` and its four origins,
`library_made_function`, `no_declaration`); puts the two side by side and explains a difference above a few percent, case by case; maps
each `lib-result` declaration to its condition with the verdicts of spike 3; and fills the table of [02](02-the-conditions.md) §9.

**Answers to write down.** Per project, the table of [02](02-the-conditions.md) §9 and its last line: of the open sites, how many under
**D**, **R**, **R+** (by the phase it waits for), **W**, **L**, **N**, and how many under no condition. Twenty sites of `other`, read
and named.

## 8. Where the answers are written

`languages/typescript/engine/15-stubs.md`, a section per spike: the question, the answer, the engine items by name, the numbers.
[02](02-the-conditions.md) gets its sizes replaced by the counts, and its §9 filled. The spike folder is deleted in the commit that
writes the answers. `corpus/t3code-effect` stays for S2 to S4's measures; say its size.

## 9. When S0 is done, and what each answer decides

| Answer | If good | If not |
|---|---|---|
| spike 2: rows resolve, calls match | S2 is built as [06](06-s2-finding-the-function.md) says | stop. The whole plan rests on matching by declaration; the owner hears it the same day |
| spike 1: the derived classes cover most sites where a function goes in | few rows to ship; W2 needs none for Effect | more rows; the plan holds, the shipped files are larger |
| spike 3: v0 writes the top of the list | the format is fixed (Q-ST2), S1 starts | each missing word is designed first; S1 waits for the words that touch the file's shape, not for the others |
| spike 4 A: most keys are bound in their own file | Q-ST1 can be answered (a), [09](09-s4-keys-and-services.md) §3 | the owner chooses with the real split in hand |
| spike 4 B: the checker tells a key from a program | `[[type]]` rows stay | S4's read is designed another way (a row on the key's base class) |
| spike 5: the ground under **R** and **R+** is large | S3 and S4 are worth building, in the order of their size | the owner sees how small, and decides |

Next: [05 step S1](05-s1-the-format-and-the-parser.md)
