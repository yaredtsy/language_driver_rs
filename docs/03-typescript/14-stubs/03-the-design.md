# 03.14.3 The design

```
the design
├── 1. a stub file
├── 2. the words ──────────────── places, steps, the three sentences; the rows of five real cases; what is fixed, and when
├── 3. how a row finds its function ── by the declaration, never by the text of the call
├── 4. which row wins
├── 5. derived rows ───────────── what the types say, as three classes and a fourth
├── 6. what the layer does with a row ── four places, each an existing one
├── 7. when a row is wrong
├── 8. where the code lives ───── and the rules of CLAUDE.md it must keep
├── 9. the commands
└── 10. how it is tested
```

**The format in §1 and §2 is a first version, called v0.** It is fixed only after S0 has written the rows of real libraries with it
([04](04-s0-measure-and-spikes.md) §4). Once users write stubs, the format is stored in their repositories, as qualnames are.
S0 is done: §2.6 says what it found, and proposes to fix the format in two parts.

## 1. A stub file

One file per library, in TOML. TOML because a person writes it: it has comments, and the `toml` crate reports an error with its line
(JSON has no comments; nothing in the repo reads YAML).

```toml
format  = 1                  # the version of this format. Required
package = "effect"           # the npm package. Required. Every row of the file is about it

[[function]]
module = "effect/Effect"     # the module, written as an import would write it
name   = "gen"               # the exported name; dots go into a namespace or an interface: "Service.of"
flow   = ["arg0.return.result -> return.result"]

[[function]]
module = "effect/Layer"
name   = "effect"
flow   = ["arg1.result -> key(arg0)"]

[[type]]
module = "effect/Context"
name   = "Key"
flow   = ["key(this) -> this.result"]
```

- An unknown key is an error, not ignored: a typo (`flows = …`) is reported with its line.
- A row with no sentence (`flow = []`) is allowed and means "this function does nothing with values": it switches off a derived row.
- `[[function]]` describes a call of the function. `[[type]]` describes any value of a library type (an interface or a class), and its
  only place is `this`.

> **TOML in two lines.** `key = value` sets a field. `[[function]]` starts a new entry of a list named `function`; the fields under it
> belong to that entry until the next `[[…]]`.

## 2. The words

### 2.1 Places

A place is where a value is, seen from one call of the function.

| Place | Is |
|---|---|
| `arg0`, `arg1`, … | the call's arguments |
| `this` | the receiver: `x` in `x.f()`. In a `[[type]]` row, the value itself |
| `return` | what the call gives |
| `outer.arg0`, … | in a row whose name ends in `()`: the arguments of the call before (§2.3) |

### 2.2 Steps

A step goes further into a place. Steps are joined with dots.

| Step | After | Is |
|---|---|---|
| `.return` | a function | what it gives when called |
| `.param0`, `.param1`, … | a function | what it is given when called |
| `.result` | a program | what it gives when run: what `await` or `yield*` of it evaluates to |
| `.member(name)` | an object | its member `name` |
| `key(place)` | — | not a step but a place of its own: the store under the key that is at `place` (§2.5) |

### 2.3 The three sentences

| Field | A sentence | Means |
|---|---|---|
| `flow` | `"A -> B"` | the value at `A` is also at `B` |
| `wraps` | `"A wraps B"` | the function at `A`, when called, calls the function at `B` with the arguments it was given |
| `keeps` | `"A"` | the function does not write a member of the object at `A` |

Each field is a list, so a function can have several sentences.

**A curried call.** `Effect.fn("x")(f)` is two calls written in one expression. A row named `fn` is about the first call,
`Effect.fn("x")`; a row named **`fn()`** is about the second call, the call of what `fn` returned, and there `outer.arg0` is `"x"`. The
analyzer already spells a library-made function this way (`Effect.fn()()` in the graph).

Two things follow from how a row is found (§3.2, decided after spike 2):

- **The `()` are counted in the text of the call.** `fn()` is the call written directly after `fn(…)`. A function kept in a name and
  called later (`const mk = Effect.fn("x"); mk(f)`) is not a `fn()` call for a written row.
- **One row per name, for every form of the call.** `Effect.fn` can also be called with the body at once, `Effect.fn(body)`. Both
  forms are "a call of `fn`", so the row `fn` is about both. Format v0 has no word that picks one overload (§3.2 says what is done
  about it).

### 2.4 Five real cases, written out

These are sketches: none has been run. S0 writes the real ones.

```toml
# React (shipped). `useCallback` and `useMemo` need no row: their types say it (§5).
[[function]]                       # memo(Component): the type does not say that it is the same component
module = "react"
name   = "memo"
flow   = ["arg0 -> return"]

[[function]]                       # forwardRef((props, ref) => …): a component that calls the function, with a ref added
module = "react"
name   = "forwardRef"
wraps  = ["return wraps arg0"]
```

```toml
# Effect (shipped). `Effect.fn("x")(f)` needs no row: its type says "same parameters" (§5, class 2).
[[function]]
module = "effect/Effect"
name   = "gen"                     # a program that gives what the generator returns
flow   = ["arg0.return.result -> return.result"]

[[function]]
module = "effect/Effect"
name   = "sync"                    # a program that gives what the function returns
flow   = ["arg0.return -> return.result"]

[[function]]
module = "effect/Context"
name   = "Service.of"              # Analytics.of({ record }) is the object
flow   = ["arg0 -> return"]
```

```toml
# zustand (the hard case, C15). `create<S>()(creator)` is curried, so the row is `create()`.
[[function]]
module = "zustand"
name   = "create()"
flow   = [
  "arg0.return -> return.return",                   # useStore() gives the state the creator returned
  "arg0.return -> return.param0.param0",            # useStore(selector): the selector is given the state
  "return.param0.return -> return.return",          # … and useStore gives what the selector returns
  "arg0.return -> return.member(getState).return",  # useStore.getState()
]
```

> **Tried by hand on 2026-12-06 (spike 3's first row): this row gives no edge on V-NOC.** The store's actions are arrows in an object
> literal that a function returns, so they are not defs, and a stub never makes one ([02](02-the-conditions.md) §1). The row also
> needs one thing the words do not have: `useStore(selector)` and `useStore()` are two forms of the call of a **made** function, so
> the two sentences that end at `return.return` cannot stand side by side. That is a form of a step, not of a row (§3.2 point 1 is
> about forms of the row's own call). Neither word is in format v0. The sketch stays here as the hard case.

```toml
# react-query (C16)
[[function]]
module = "@tanstack/react-query"
name   = "useMutation"
wraps  = ["return.member(mutate) wraps arg0.member(mutationFn)"]
```

```toml
# What a library leaves alone (C19). The bundled libraries are the package "typescript:lib".
[[function]]
module = "typescript:lib"
name   = "JSON.stringify"
keeps  = ["arg0"]
```

### 2.5 Keys

A **key** is a declaration of the project that a library uses as the name of a stored value: the class `Analytics`, the constant
`ThemeContext`.

```toml
[[function]]                       # Layer.effect(Key, program): bind
module = "effect/Layer"
name   = "effect"
flow   = ["arg1.result -> key(arg0)"]

[[function]]                       # Layer.effect(Key)(program): the curried form, the same sentence
module = "effect/Layer"
name   = "effect()"
flow   = ["arg0.result -> key(outer.arg0)"]

[[type]]                           # yield* Key: read
module = "effect/Context"
name   = "Key"
flow   = ["key(this) -> this.result"]

[[function]]                       # const Ctx = createContext(d): the key is what the call returns
module = "react"
name   = "createContext"
flow   = ["arg0 -> key(return)"]

[[function]]                       # useContext(Ctx): read
module = "react"
name   = "useContext"
flow   = ["key(arg0) -> return"]
```

`key(P)` means something only when the expression at `P` is **a name the checker resolves to one declaration** (a class or a `const`),
or, for `key(return)`, when the call is the initializer of a `const`. Anywhere else the sentence does nothing at that call, and the
call is counted (`key_not_a_name`). So a key is always a place in the code that can be pointed at, never a computed value.

What a read gives when the request never passed a bind is a rule of its own: [09](09-s4-keys-and-services.md) §3.

### 2.6 What is fixed, and when

Proposed on 2026-12-06, after S0. The owner's answer to Q-ST2 decides it.

Spike 3 tried the rows on real sites, five for each row that could draw
([`languages/typescript/engine/15-stubs.md`](../../../languages/typescript/engine/15-stubs.md), "Spike 3"). What that says about each
part of the format:

| Part | Run on real code? | Proposed |
|---|---|---|
| the file: TOML, `format`, `package`, `[[function]]`, `module`, `name` with its dots and its `()` | yes: spike 2's eleven cases; the 100 most used Effect names of T3 resolved | **fixed now** |
| how a row finds its function (§3.2, §3.3a); which row wins (§4); an unknown field is an error; `flow = []` switches a derived row off | yes: by the name, with the numbers of §3.2 | **fixed now** |
| the sentences `flow = ["arg0 -> return"]` and `wraps = ["return wraps arg0"]` | yes: the only sentences that drew an edge on their five sites (`memo` and `forwardRef` written; `useCallback`, `useEffectEvent` and `Effect.fn()` derived, the same two sentences) | **fixed now**. W2 reads these two and no other |
| the steps `.return`, `.param0`, `.result`, `.member(name)`; `outer.arg0`; `key(…)`; `keeps`; a `[[type]]` row | written for real rows. **No row that uses one drew an edge** on the sites tried: each waits for S3, for S4, or for a def that does not exist | **read by the parser, not fixed yet.** Each is fixed at the tag of the step that reads it: S3 for the steps, `outer` and `keeps`; S4 for `key(…)` and `[[type]]` |

**Why not all at once.** Spike 3 worked by one rule: a row that can be said and draws nothing is not ground. The same holds for a
word. S3 and S4 are outlines with design items left open, and what `.result` or `key(return)` means exactly is what those designs
decide. Fixing those words today would promise users something no code has read.

**What it costs.** Nothing in S1's code: the parser reads the whole grammar of [05](05-s1-the-format-and-the-parser.md) §4 as planned,
and the shipped rows are inside the binary, so they change with it. Two things are added:

- `stubs check` says of a row whose sentence no step of this version reads: "read; not used by this version". A user who writes a
  `key(…)` row before S4 must be told that it does nothing, whatever is decided here.
- The user's guide marks each word "fixed" or "may change".

**The three things spike 3 could not say stay out.** None sits on a row that draws an edge today, and two of them may never need a word:

| Missing | Where it showed | Why it waits |
|---|---|---|
| **the chain**: `x.pipe(f, g)` is `g(f(x))` | every `map` / `flatMap` row on T3 sits inside a `pipe` | `pipe`'s own types say it: `pipe<A, B, C>(this: A, ab: (_: A) => B, bc: (_: B) => C): C` (read in `effect` 4.2.0, `Pipeable.d.ts`). So the chain is a candidate for a **derived** class, as class R is, and then no row writes it. Not tried. S3's design round decides |
| **a form of a step**: `store(sel)` against `store()` | zustand: 242 and 11 sites on V-NOC | the made function's type has both forms: `(): S` and `<U>(selector: (state: S) => U): U` (read in zustand's `react.d.ts`), and the second is class R at that call. So a call of the made function may be answered from its own resolved signature, with no word. Not tried. And the row draws nothing until a store's actions are defs ([`13-wrapped-functions/10`](../13-wrapped-functions/10-w1c-members-written-in-place.md)) |
| **a form of the row's own call**: `Effect.map(self, f)` against `Effect.map(f)` | 116 names on T3 | every one tried draws nothing outside a chain. Decided with the chain |

**From 1.0.0 (D90; before it, any part may change when the change pays, named in the tag notes): a file that is valid today means the same in every later version.** A new word, a new field or a
new derived class may add meaning. It may not change what an existing row says. So a row with no word for a form is about every
form (§3.2 point 1), for good. An older analyzer that meets a newer file reports the unknown word or field with its line and skips
that row or that file (§7): loud, never half-read. `format` changes only if this rule ever has to be broken.

## 3. How a row finds its function

### 3.1 Never by the text of the call

Probed on 2026-12-05 with the built CLI (`cli-w1-4a`) on a scratch project with `effect` 4.2.0: the graph names one library function
three ways, by how the file imports it.

| The file writes | The graph's external name |
|---|---|
| `import * as E from "effect/Effect"` · `E.gen(…)` | `E.gen` |
| `import { Effect } from "effect"` · `Effect.gen(…)` | `Effect.gen` |
| `import { gen as make2 } from "effect/Effect"` · `make2(…)` | `gen` |

A row matched against that text would work in one file and miss in the next. (That name is a label for people; this plan does not
change it.)

### 3.2 By the declaration of the name that is called

The checker can answer two different questions about a call, and a stub needs the right one for each kind of row.

| Question | The checker's answer | Belongs to | Used for |
|---|---|---|---|
| **which function** is called? | what the callee's name is, followed through import aliases to its declaration (the callee's *symbol*) | one export of one module | a **written** row |
| **which call signature** was picked? | the resolved signature and its declaration | a **type**: two exports declared with one type share it | a **derived** row (§5) |

```
once per program, for each row
    module "effect/Effect"  ──resolve as an import──▶  the file effect/dist/Effect.d.ts
    name "fn" or "fn()"     ──the file's export─────▶  the declaration of `fn` itself: `export declare const fn`
                                                       (a function declaration: every overload)
                                                       kept in a set, with the row's count of `()`

at a call   Effect.fn("x")(f)
    1. go down the callee through the calls written in place: the base is `Effect.fn`, and this call is 1 call after it
    2. the base is a name (`gen`) or a member (`Effect.fn`, `svc.of`): ask the checker what that name is,
       through import aliases                       ──▶  its declaration
    3. is that declaration in the set, with a row that has 1 `()`?   ──▶ the written row
    4. no written row: the row derived from this call's resolved signature (§5)
```

**Why not the resolved signature.** The first draft of this section climbed from the resolved signature's declaration to "the export
it belongs to". Spike 2 ran it on T3 Code's server with `effect` 4.2.0 linked (2026-12-05, the spike binary of commit `2ac2469`):

| Route from a call to a row | On the fixture | On T3's server |
|---|---|---|
| climb from the resolved signature to the declaration it is written in | 11 of 11 cases | the row `fn()` matches **0 of 3,728** calls. Effect declares `fn: fn.Traced & {…}`, so the signature of `fn("x")(f)` is written in the type `fn.Traced`, and the climb ends at a type, not at `fn` |
| the signature is one of the signatures of the export's **type** (the coder's second route) | 11 of 11 | `fn()` matches 3,728 of 3,728. But `fnUntraced` and `fnUntracedEager` are both declared `fn.Untraced`: **each of the two rows claims the same 838 calls**, and T3 never calls `fnUntracedEager` (0 files, by text) |
| the name that is called (this section) | **not run** | **not run**: S0 sitting 1c |

The climb told the truth: a signature belongs to a type. A written row is about a function, and what says which function a call
names is the callee. That is also how the analyzer finds the library leaf it draws today: `external_declarations` in `sem/resolve.rs`
asks `get_symbol_at_location_exported` for the callee, follows `get_aliased_symbol`, and reads the symbol's declarations.
(`library_bind` reads the resolved signature instead; for a method of an interface the two give the same declaration.)

**What follows, and is accepted:**

1. **Every form of a call shares one row.** `fn("x")` and `fn(body)` are both the first call of `fn`. A sentence is read at one call
   with the values that are there, so a row can be written for a name only when its sentences are true for every form.
   **A name whose forms need different sentences gets no written row in format v0**: spike 3's verdict for it is "needs a word: which
   form". Seen so far: Effect's two-way functions, `Effect.map(self, f)` and `Effect.map(f)` (most of C8); and `fn(body)(x)`, which
   is the call of the function that was made, against `fn("x")(f)`, which makes one. `Effect.fn` itself needs no written row: its
   derived row (class 2) is read from the signature, and is right in both forms. S0 counts the forms per name, so the word is decided
   with numbers (Q-ST2). Adding it later changes no file already written.
2. **A library function reached through a value has no written row.** Kept in a name (`const mk = Effect.fn("x"); mk(f)`),
   taken out of an object (`const { gen } = Effect`), passed as an argument: the callee is then a name of the project. The call is
   counted. Its **derived** row still applies, because that is read from the signature. Reaching the written row there is a question
   of values, not of names: [08](08-s3-values-through-a-library.md) §3, design item 2. On T3's server every `fn("x")` is called in
   place, so this is 0 for `fn`.
3. **A derived row at such a call cannot be switched off by a row** (`flow = []` needs a name to hang on). The check of §7 still
   guards it. S0 counts how many derived rows are used at a call whose callee is a project name.

**Engine items.** A row → its declarations ran in spike 2 with public items only: `Program::get_resolved_modules`,
`tsrs_module::new_resolver(…).resolve_module_name`, `Checker::get_exports_of_module_exported`, `get_aliased_symbol`,
`get_merged_symbol_exported`, `get_global_symbol_exported`, and a symbol's `exports`, `members` and `declarations`. The call side of
this section uses `get_symbol_at_location_exported` and `get_aliased_symbol`, both used in `sem/resolve.rs` today. The full list goes
into `languages/typescript/engine/15-stubs.md` at S0's end.

### 3.3 Three states of a row

| State | Means | Said by `stubs check` |
|---|---|---|
| **matched** | the module's file is in the program and the name is one of its exports | the declaration's file and line |
| **idle** | the module's file is not in the program | nothing wrong: a shipped file has many idle rows |
| **broken** | the module's file is in the program and has no such export | "matches nothing": the library changed, or the row has a typo |

### 3.3a Which module a row names

**`module` is the module that declares the function**, written as an import would write it: `effect/Effect`, not `effect`. When the
package does not let that file be imported (the function is declared in an internal file), it is the public module that re-exports
it: `@tanstack/react-query` for `useMutation`.

Why a rule is needed: a row is looked up through its module's file, and only files that are **already in the program** are looked at.
Spike 2 found both sides of it (2026-12-05):

| The row says | The project writes | The row is |
|---|---|---|
| `effect` · `Effect.gen` | only `import { Effect } from "effect/Effect"` and the like (the Effect probe) | **idle**: `effect/dist/index.d.ts` is not in the program, though the probe calls `gen` 3 times |
| the same row | T3's server: 6,747 submodule imports and none of `effect` (the supervisor's count) | idle in sitting 1 (the supervisor's report). **Matched** in the run of `2ac2469`, where T3's own packages are linked in: no file under `apps/server/src` writes `from "effect"`, files of `packages/contracts` do. That those files are what changed it is likely and not checked. Either way the answer hangs on an import outside the code being read |
| `effect/Effect` · `gen` | either project, and a project that writes only `from "effect"` (the fixture's case 3) | **matched**: 3 calls on the probe, 2,120 on T3's server |

The file that declares a function is in the program whenever the function is called, whatever the project's imports look like. A
file that only re-exports it is there only when some file of the program imports it. So with this rule, **a row is idle only when the
project does not use the function**, which is what "idle" should mean.

The other two ways were weighed and are not taken:

- **The analyzer loads the row's module when it is missing.** A shipped file with rows on `effect` would make every project that
  uses one Effect module load Effect's whole index: memory, time, and a program the checker did not have before. No.
- **A row lists several modules.** Not needed while the rule above holds. It can be added later without changing a file already
  written, so it is left out of format v0.

What keeps the rule from being a trap for the person who writes a row:

- `stubs missing` prints a row with the declaring module already written.
- `stubs check` says more than "idle" when the row's package has other files in the program: "idle: `effect` (the main module) is not
  loaded, and 212 other files of the package are. A function is found through the module that declares it."
- The shipped files have a test: every row is matched when only its own module is imported (S5, "keeping shipped files true").

**Checked in S2 step 6 (2026-12-10, `2d493bf`):** tsrs has the function an editor uses, `get_module_specifiers`. For a package's
main file it answers the bare name (`pkg`); for a file the package's `exports` hides it answers a relative path
(`../node_modules/pkg/internal/impl`), which a row cannot use. So `stubs missing` asks it first, then tries the bare modules of the
same package that the project imports, and keeps a module only when a row naming it would match the declaration. With none, it prints
the declaring file's path, marked `(no module a row can name)` ([06](06-s2-finding-the-function.md) §6).

### 3.4 A project with no dependencies installed

The checker has no declaration for a library call there, so no row matches and nothing is derived. That is counted
(`stub_no_declaration`) and said once. **Nothing falls back to the text**: a text match is a guess (rule 8).

## 4. Which row wins

For one call: the **user** row of the function it names, else the **shipped** row, else the row **derived** from its resolved signature
(§3.2). A row replaces the ones below it whole; sentences are not merged. Two rows for one declaration at the same level are a
problem that is reported, and the first by (file, line) is used,
so the output never depends on the order files were read (rule 9).

## 5. Derived rows

Read from the declaration the call resolved to, before its type parameters are replaced, with the engine items spike A named
([`languages/typescript/engine/14-wrapped.md`](../../../languages/typescript/engine/14-wrapped.md)). This is the one place a row
comes from the resolved signature and not from the callee's name (§3.2): what the types say is true of the signature, whoever holds
the function.

| Class | The declaration shows | The row it gives | Example |
|---|---|---|---|
| 1 | the first parameter's type **is** a type parameter, and it is the return type | `flow: arg0 -> return` | `useCallback<T>(callback: T, deps): T` |
| 2 | the parameter and the return type each have one call signature, with the same parameter types, at least one | `wraps: return wraps arg0` | `Effect.fn("x")`'s `(body: (...args: Args) => …): (...args: Args) => …` |
| R (new) | the first parameter is a function type whose return type **is** a type parameter, and that is the return type | `flow: arg0.return -> return` | `useMemo<T>(factory: () => T, deps): T` |
| 3 | anything else | none | `Effect.gen`, `memo`, `lazy` |

Classes 1, 2 and 3 are spike A's, measured. **Class R is new and not measured**: S0 counts it.

A derived row is weaker than a written one in one way only: it is true as far as the types are true. A function typed `<T>(x: T): T`
that returns a copy is described wrongly; a written row with `flow = []` corrects it.

## 6. What the layer does with a row

Four places use rows. Each exists today or is in an accepted plan; none is a new pass over the code.

| Place | Today | With rows | Step |
|---|---|---|---|
| a name that holds a wrapped def is **called**: `record("x")` | a library leaf (`Effect.fn()()`), or unresolved | a class 1 or class 2 row for the wrapper: the name **is** the def | [W2](07-w2-links-by-name.md) |
| the value of a call into a library: `eval(Call)` on an `External` target (TC6 §4) | unknown, counted `external_call_result` | the row's `flow` sentences give the value | [S3](08-s3-values-through-a-library.md) |
| the trust rule: an object handed to a library is opened (D66) | always opened | not opened when a `keeps` row names that argument | S3 |
| a read of a key | — | the values bound to the key | [S4](09-s4-keys-and-services.md) |

**A program and its result are one value in the layer.** TC6 already decides this for a promise ("`await e` is `e`'s value"). S3 says
the same for `yield* e` and for what a generator function gives. So `.result` costs the layer nothing: in a row it tells the reader
that the value is taken after the program ran, and on a key it is where the read happens.

## 7. When a row is wrong

| What goes wrong | What catches it |
|---|---|
| the file cannot be read as TOML, or has an unknown field or word | the parser: a problem with file and line; the rows that could be read are used |
| the row names a function the library does not have | `broken` (§3.3) |
| the row says a value flows where it does not | **the tripwire**: a function the layer draws at a site must fit the type the engine gives that site. If not, the site is marked `value_type_mismatch`, counted, and the engine's answer is kept beside it (D61) |
| the row is right today and the library changes | `broken`, or the tripwire |
| the row is never used | `stubs check` says which rows no call used |

A wrapped def is compared by the type of its **holder**: for `const record = Effect.fn("x")(function* (e: string) {…})` the check uses
the type of `record` (a function that returns an Effect), not the type of the generator inside. It is the holder's value that flows.
`[check]` in W2: where the tripwire reads a def's type today. **Answered (W2 step 0, [07](07-w2-links-by-name.md) §4)**: `Sem::fits`
reads the function's own type, and W2 makes it read the holder's. **Amended there too**: a row that says *the name is the function*
(W2's `flow`/`wraps` on a wrapper) is **not** caught by the tripwire. The site's type comes from the holder, and so does the type `fits`
compares, so a lying row draws an edge nothing marks. The tripwire catches a value drawn where a different value's type stands (S3, S4).

What a stub cannot hurt, whatever it says: a def's name, range or parent; a site the engine resolved; another project.

## 8. Where the code lives

```
languages/typescript/
├── stubs/                         the shipped files: react.toml, effect.toml, lib.toml (the bundled libraries), …
└── crates/
    ├── typescript-analysis/src/
    │   ├── stubs/                 no engine in here (rule 4): written as if it were core's
    │   │   ├── model.rs           Stubs, Row, Target, Sentence, Place, Step, Problem
    │   │   ├── place.rs           "arg0.return -> return" → Sentence
    │   │   ├── parse.rs           TOML text → rows and problems
    │   │   └── shipped.rs         include_str! of the shipped files
    │   └── sem/stubs.rs           a row → the library's declarations; a call → its row; the derived classes
    └── typescript-cli/src/main.rs reads the user's files; the `stubs` commands
```

| Rule of `CLAUDE.md` | How it is kept |
|---|---|
| 1, no product words | the folder a user's stubs are in is a path given to the CLI or by the driver; the analyzer names no folder |
| 2, text in, data out | the library crate never opens a file. The CLI reads the user's files and passes `(origin, text)` pairs; the shipped files are in the binary |
| 3, chosen public API | `lib.rs` exports `Stubs`, `StubProblem` and nothing of the format's inside; both `#[non_exhaustive]` |
| 4, one engine module | `stubs/` imports no engine; `sem/stubs.rs` does the matching and gives back ids, never a node |
| 5, `core/` and the rule of two | the format starts in `typescript-analysis`. It moves to `core/` in S5, when Python reads its six rows with it |
| 8, never fail | parsing gives `(Stubs, Vec<StubProblem>)`: there is always a `Stubs`, possibly empty |
| 9, same input, same output | rows sorted by (module, name); problems by (file, line); a set of declarations is only asked "is it in", never iterated for output |
| a summary is a function of its key and the code (`12-context-layer/03-design.md` §8) | the stubs are part of "the code": their digest is in the session's stamp, so a changed stub is a changed input |

> **🦀 `include_str!`.** `include_str!("../../../stubs/react.toml")` is replaced at build time by the file's text, as a `&'static str`.
> So the shipped stubs travel inside the binary and nothing is read from disk at run time. If the file is missing, the build fails.

> **🦀 Why a pair and not a `Result`.** `Result<Stubs, Error>` would force "all or nothing": one bad row and the user has no stubs.
> Returning `(Stubs, Vec<StubProblem>)` gives the good rows **and** the list of what was skipped. Rule 8's `Option` is for analysis
> steps; this is reading the user's input, where the user needs to be told what is wrong and where.

**A new dependency.** `toml` is in `languages/python/Cargo.lock` and `languages/rust/Cargo.lock`, not in TypeScript's or core's. S1 adds
it to the TypeScript workspace at the version Rust's lockfile has; S5 adds it to `core/`. If you would rather not have it in `core/`,
the other choice is JSON with `serde_json` (in every lockfile), at the price of no comments. Question Q-ST4.

## 9. The commands

| Command | Does | Step |
|---|---|---|
| `typescript-cli stubs check <dir> <file> [--stubs <dir>]…` | reads the stub files; prints every problem; for each row: matched (where), idle or broken; with `--used`, how many calls used it | S1 (the reading), S2 (the matching), S3 (`--used`) |
| `typescript-cli stubs missing <dir> <file>` | lists the library functions that are given a project function or whose value is called, and have no row and no derived class; most used first | S2 |
| `typescript-cli calls … [--stubs <dir>]… [--no-shipped-stubs]` | the analysis with the user's stubs; without the shipped ones, for tests and for comparing | S1 |

`stubs missing` is how a user finds out what to write. It is CodeQL's model editor as one command.

## 10. How it is tested

- **A fixture per shipped row** (`CLAUDE.md`: every behaviour has a fixture). The fixture has a small fake package under
  `node_modules/`, as `sem/tests.rs` `with_node_modules` has today, so no test downloads a library.
- **A test that the shipped files load with no problem**, and one that every shipped row is `matched` against the fake packages.
- **Against the real library, by hand at a release**: `stubs check` on the Effect probe and on V-NOC must show no `broken` row. The real
  packages are not in git.
- **The format**: one test per kind of problem (bad TOML, unknown field, unknown word, a step after the wrong kind of place, two rows
  for one function), each with the expected file and line.
- **No library name in the code**: every name is in a `.toml` file. `check-all.sh --static` can check that `effect`, `react` and
  `zustand` appear in no `.rs` file outside tests. `[check]` in S1.
- **Stubs off is today**: with `--no-shipped-stubs` and no user file, every snapshot is unchanged.

Next: [04 step S0](04-s0-measure-and-spikes.md)
