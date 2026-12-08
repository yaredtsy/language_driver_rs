# 03.13.7 Step W0: measure, and two spikes

```
W0  (no shipped code changes)
├── 1. what W0 answers, and who does what
├── 2. the measure ─────────────── what the first rule would name, read by a person
│     ├── the list, by codebase
│     └── three things the list shows
├── 3. spike A ─────────────────── can the checker show a wrapper's declaration? (for W2)
├── 4. spike B ─────────────────── does "go to implementations" find an object's property? (for W3)
├── 5. where the answers are written
└── 6. when W0 is done
```

## 1. What W0 answers, and who does what

| Question | Blocks | Who | How |
|---|---|---|---|
| What does the first naming rule name, and is the junk acceptable? | W1 | the reviewer session counts; **you read the list** | §2. Done below; your reading is what is left |
| Can tsrs show, at a call `wrap(f)`, the wrapper's **declared** parameter and return types? | W2 only | the coder | §3 |
| Does the engine's "go to implementations" list a property of an object literal? What does it cost? | W3 only | the coder | §4 |

**W1 does not wait for the two spikes.** They can run beside W1, or after it.

> **Spike**: a small throwaway program that answers one question about the engine. It lives in `languages/typescript/spikes/` as its own tiny
> workspace and is deleted when its answer is written down (CLAUDE.md, "How to work here").

## 2. The measure

The rule measured is the one [08](08-w1-the-outline.md) §2 builds: the shared shape, filters (a) (b) (c), and (d) "the function is the
first argument of its call". Counted with the TypeScript parser, tests left out ([06](06-recommendation.md) §6). The scripts are kept
outside git, with the session's hand-off notes (folder `wrapped-functions/scripts`); `rule.cjs` prints this list.

### 2.1 The list

How to read the last column: **A** a function, wrapped (what we want) · **B** a named computation (a value that runs: defensible) ·
**E** the name is something else and the function only builds or feeds it (misleading) · **F** a helper call on data (junk).

**The holder matters for the totals.** The script counts a function held by any object property. The rule of 08 names only a
property of a `const` object literal (D21's holders), so it names fewer:

| | T3 server | T3 web | V-NOC | vscode |
|---|---|---|---|---|
| counted below | 3,673 | 666 | 176 | 605 |
| held by a `const`, a class property, or a property of a `const` literal: **what W1 names** | **3,142** | **620** | **176** | **494** |
| held by a property of a literal that is returned or passed: `return { record: Effect.fn(…)(…) }` | 531 | 46 | 0 | 111 |

The last row is real functions (service methods written in place) that W1 does not name. Naming them means widening D21's holders,
which is a later, separate decision; adding them later breaks nothing.

**T3 Code `apps/server`: 3,673 counted**

| Callee | Count | What it is |
|---|---|---|
| `Effect.fn(…)`, `Effect.fn`, `Effect.fnUntraced` | 2,993 | A |
| `Effect.gen` | 464 | B: a program |
| `McpToolAccess.reads`, `.actsAsCaller`, `.writes…` (the project's own wrappers) | about 76 | A |
| `Effect.suspend`, `Effect.sync`, `Effect.promise`, `Effect.callback`, `Result.try` | about 68 | B |
| `.filter`, `.map`, `.flatMap`, `.find` on a top-level constant | about 23 | F |
| `NodeNet.createServer`, `NodeHttp.createServer`, `….appendPreResponseHandler` | about 10 | E: the name is a server |

**T3 Code `apps/web`: 666 counted**

| Callee | Count | What it is |
|---|---|---|
| `useStableCallback`, `useEffectEvent`, `Effect.fn(…)` | 278 | A |
| `Atom.family`, `Atom.make`, `Effect.gen`, `Stream.callback` | 135 | B |
| a store hook with a call in its selector: `useComposerDraftStore`, `useRightPanelStore`, … | about 65 | F |
| `lazy` | 33 | E: the name is a component, the function loads it |
| `create(…)`, `create`, `createJSONStorage` | 18 | E: the name is a store |
| `.filter`, `.map`, `.find`, `.flatMap` on a top-level constant | about 26 | F |

**V-NOC frontend: 176 counted**

| Callee | Count | What it is |
|---|---|---|
| `useCallback`, `React.useCallback`, `useEffectEvent`, `forwardRef`, `React.forwardRef` | 101 | A |
| `useMemo`, `React.useMemo` | 61 | B: the name holds **data** |
| a store hook with a call in its selector | 6 | F |
| `create`, `lazy` | 5 | E |

**vscode `src`: 605 counted**

| Callee | Count | What it is |
|---|---|---|
| `derived` (without an owner in front) | 253 | B |
| `.map`, `.filter`, `.flatMap`, `.find`, `.some` on a top-level constant | about 85 | F |
| `toDisposable`, `autorun`, `disposableTimeout` | 96 | E: the name is a handle to stop something |
| `createCancelablePromise`, `createSingleCallFunction`, `Event.any(…)`, `Event.once(…)` | about 51 | A or B |

### 2.2 Three things the list shows

1. **`useMemo` is the largest doubtful group in a React app.** `const sorted = useMemo(() => sort(items), [items])` gives a def named
   `sorted` whose body is the arrow. By the rule it is the same as `Effect.gen` and `derived`: a named computation. If you do not want
   it, no text rule separates it from `useCallback`; the way out is the fact on the def (`wrappers: ["useMemo"]`), which V-NOC can hide.
2. **Group F is small on Effect code (under 1%) and about 10 to 15% on the others.** It is `CONSTANT.filter((x) => f(x))` at the top of
   a file, and a selector that calls something. Both pass filter (b) because the first name is declared in the file.
3. **Filter (c) makes "is a def" depend on the body.** `const pick = useCallback(() => item, [item])` is not a def (no call inside);
   add a `log(item)` and it is one; remove it and the def is gone, with its marker. A held arrow (`const f = () => item`) never
   behaves so. It is the price of dropping the selectors. Question **Q-WF7** ([06](06-recommendation.md) §4).

## 3. Spike A: the wrapper's declaration

**Question.** For a call `wrap(f)` or `wrap(opts)(f)` where `f` is a function written in place, can tsrs give us, without instantiating
the type parameters, (1) the declared type of the parameter `f` is passed to, and (2) the declared return type of the same signature;
and can we compare the two?

**The three classes to tell apart** ([05](05-the-options.md) §3):

| Class | Evidence on the declaration | Fixture |
|---|---|---|
| 1 | the parameter's type and the return type are the **same type parameter** | `function memo<T>(f: T): T` |
| 2 | both are callable, and their parameter lists are the same types, with at least one parameter (for a rest parameter: the same type parameter) | `Effect.fn("x")(function* (a: string) {})` · `function debounce<A extends unknown[]>(f: (...a: A) => void): (...a: A) => void` |
| 3 | anything else, and every pair with no parameters at all | `function watch(f: () => void): () => void` · `lazy(() => import("./x"))` |

**Program.** `languages/typescript/spikes/w0-wrapper-declaration/`, its own workspace on the same tsrs pin as `languages/typescript`.
It loads a project, and for every `const x = <call>` whose call has a function written as its first argument, prints one line:
the file and line, the callee text, the class, and the two types as the checker prints them.

**Run it on:** a hand-written fixture with one line per row above; the Effect probe (the 60-line program of
[01](01-the-problem.md), kept with `effect` 4.2.0 installed in the corpus folder as `effect-probe`); the V-NOC frontend (the reviewer
runs that one).

**Answers to write down:** the engine items used, by name; the class of `Effect.fn`, `Effect.gen`, `useCallback`, `forwardRef`, `lazy`,
`create`; whether an overloaded wrapper gives the declaration of the overload the call chose; the time per call.

**Also look at, since the spike is there:** the probe of 2026-12-03 saw `Memo()` reach the def `Memo` through an identity-typed `memo`
(written `const Memo = memo(function Memo() {…})`). Say which engine step does that, so class 1 is known to be free or not.

## 4. Spike B: implementations of a member

**Question.** At a member call through a project interface (`w.write()`, `analytics.record("x")`), does the engine's "go to
implementations" (`tsrs_ls`, `provide_implementations`) list:

| Case | Fixture |
|---|---|
| a method of a class that `implements` the interface | `class JsonWriter implements Writer { write() {} }` |
| a property of an object literal with a type annotation | `const w: Writer = { write: () => {} }` |
| a property of an object literal passed where the interface is expected | `use({ write() {} })` with `function use(w: Writer)` |
| a shorthand property naming a wrapped function | `Analytics.of({ record })` in the Effect probe |
| an object returned from a function whose return type is the interface | `function make(): Writer { return { write() {} } }` |

**Program.** `languages/typescript/spikes/w0-implementations/`. For each member call whose target is a signature without a body, print
the implementations the engine lists, each with file, line and kind of node.

**Answers to write down:** which cases are found; for the ones that are not, whether the checker has another way (the contextual type of
the literal); the time for one question on the Effect probe and on the V-NOC frontend; whether the result is stable across two runs.

## 5. Where the answers are written

`languages/typescript/engine/14-wrapped.md`, one section per spike: the question, the answer, the engine items by name, the numbers.
The list of §2 stays here. The spike folders are deleted in the commit that writes the answers.

## 6. When W0 is done

- You have read §2 and answered Q-WF1, Q-WF2, Q-WF4 and Q-WF7: W1 can start.
- Spike A is answered: W2 has its design or is dropped. Spike B is answered: W3 has its design or is dropped.

Next: [08 step W1, the outline](08-w1-the-outline.md)
