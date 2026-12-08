# 03.14.1 The idea

```
the idea
├── 1. what was asked, and what the search would have done
├── 2. the idea: say what the library does, then follow the value
├── 3. three sources of one kind of row
├── 4. five rules a stub can never break
├── 5. what others built (and what we take from each)
└── 6. what this replaces in the plan
```

## 1. What was asked, and what the search would have done

The wrapped-functions plan had a step W3 for services. Its mechanism (V2, [`13-wrapped-functions/05`](../13-wrapped-functions/05-the-options.md) §5)
was: at a member call on an interface, ask the engine's "go to implementations" and draw every result, marked "possible".
Spike B showed the engine can do it. The review of 2026-12-05 found four reasons not to build it:

| | What the search does | Why it is wrong here |
|---|---|---|
| 1 | it lists a literal **passed by a caller** (`use({ write() {} })`), and props objects | D60: where nothing is known, the default the code writes is used; what callers pass is never searched for |
| 2 | it lists implementations as "possible" | D36 and Q-TC5: an edge has one meaning, "is called"; implementers are never listed |
| 3 | it draws the real function and every test double | 188 of T3 Code's 239 server services have a test double ([`13-wrapped-functions/05`](../13-wrapped-functions/05-the-options.md) §5) |
| 4 | it needs the engine's editor layer, with a second checker, and a search of the whole program for each member name | an edge of one file would change when a mock is added in another |

My recommendation of V2 in [`13-wrapped-functions/06`](../13-wrapped-functions/06-recommendation.md) missed rows 1 and 2. It is withdrawn (D82).

## 2. The idea: say what the library does, then follow the value

The layer already follows a value through project code: a function passed as a parameter (TC2), held by a variable (TC3), put in an
object (TC4), stored on an instance (TC5). It stops at one place only: **a call into a library**, because we never walk a package.

So the missing knowledge is small and local: for *this* library function, where does the value go? That is one sentence per function:

| Code | The sentence |
|---|---|
| `useCallback(f, deps)` | what it returns is `f` |
| `useMemo(() => v, deps)` | what it returns is what `f` returns |
| `Effect.fn("x")(f)` | what it returns is a function that calls `f` with the same arguments |
| `Effect.gen(f)` | a program that gives what `f` returns |
| `Layer.effect(Key, program)` | what the program gives is stored under `Key` |
| `yield* Key` | gives what is stored under `Key` |
| `JSON.stringify(o)` | it does not change `o` |

A file of such sentences is a **stub**. The layer reads the sentence at the one place it stops today, and goes on.

## 3. Three sources of one kind of row

```
a row for `useCallback`
├── derived: its declaration is `<T extends Function>(callback: T, deps): T` ── the type says it: no file needed
├── shipped: `stubs/react.toml` in this repo ────────────────────────────────── for what the types do not say (`memo`, `forwardRef`)
└── user: a file in the user's project ──────────────────────────────────────── for a library we do not ship, or to correct ours
```

All three become the same data, and one piece of code uses them. On one function, a user row replaces a shipped row, and a shipped
row replaces a derived one. The derived source matters most: W0's spike A showed the declaration's types can be read
([`languages/typescript/engine/14-wrapped.md`](../../../languages/typescript/engine/14-wrapped.md)), and on V-NOC 95 of the calls it
looked at are "returns its argument" by type alone. **A user writes a row only for what a library's types cannot say.**

## 4. Five rules a stub can never break

1. **A stub adds an edge, never a def.** Which functions have a name is the outline's rule (D76), with no stub read. So a stub can
   change, be removed or be wrong, and no stored name moves.
2. **The layer adds, never removes.** Where the engine already resolved a site, its answer stays (`12-context-layer/03-design.md` §7).
3. **A wrong row is caught, not trusted.** A function drawn through a row passes the tripwire like any other: it must fit the type
   the engine gives the site. A row that no longer matches its library reports "matches nothing".
4. **A bad file never fails a request.** A row that cannot be read is skipped, counted and listed with its file and line.
5. **A value that came through a key is never called complete.** The site keeps the engine's open answer beside what is known, because
   another provider may be given at run time.

## 5. What others built (and what we take from each)

| Tool | What it has | What we take |
|---|---|---|
| CodeQL, "models as data" | rows in YAML: a function, a path into it, "from this place to that place"; shipped packs and user packs; an editor that lists the library calls with no model | the shape of a row; the command that lists what is missing |
| Pysa (`.pysa` files) | models written as Python signatures; every model is verified against the real signature | verification at load. **Not** the repeated signature: Pysa's models broke when a library's signature changed (its issues 441 and 941) |
| Clang API notes | a YAML file beside a library that adds facts without touching its headers | one file per library, found by the library's name |
| flow-typed, Sorbet RBI | a shared folder of community files; a test per file; generated files apart from hand-written ones; `check-shims` | a fixture per shipped row; the check command; derived rows kept apart from written ones |
| django-stubs + its mypy plugin | type stubs, plus code that runs Django to know the models | the warning: a plugin per library is code we would have to trust and run. PEP 681 replaced such plugins with one declaration |
| Clang's BodyFarm | a hand-written **body** for a few library functions | not taken: a body needs a second evaluator per language; a row is read by one |

Links are in [11](11-steps-and-decisions.md) §5.

## 6. What this replaces in the plan

| Was | Now |
|---|---|
| W3 = V2, the search ([`13-wrapped-functions/06`](../13-wrapped-functions/06-recommendation.md)) | step S4 here: keys |
| W2 = links by name, by class of evidence | the same rule, written here as [07](07-w2-links-by-name.md): the classes are **derived rows**, and a written row can say what the types do not |
| TC10, "a table of library functions", not planned ([`12-context-layer/11-later.md`](../12-context-layer/11-later.md) §4.2) | steps S1 to S3 here. TC10's four kinds of row are conditions C1, C5, C19 and C20 of [02](02-the-conditions.md) |
| D65: no hand-written table, postponed | replaced by D82. D65's own "later way that needs no table" is the derived source |
| D66: an object handed to a library is open, "revisit only if the layer can read what the library does" | a `keeps` row is that reading (condition C19) |
| Python's `SIGNATURE_KEEPING`, six names compiled into `sem/mod.rs` | six rows of the same format (S5) |

Next: [02 the conditions](02-the-conditions.md)
