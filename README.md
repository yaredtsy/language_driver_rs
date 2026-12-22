<h1 align="center">language_driver_rs</h1>

<p align="center">
  <b>Call graphs that follow what you pass, for Python, TypeScript, JavaScript, Rust and Bend.</b><br />
  The code analyzers behind <a href="https://github.com/yaredtsy/vnoc">V-NOC</a>, as Rust libraries and small command-line tools.
</p>

<p align="center">
  <a href="https://github.com/yaredtsy/language_driver_rs/actions/workflows/ci.yml"><img src="https://github.com/yaredtsy/language_driver_rs/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-Apache--2.0-blue.svg" alt="Licence: Apache-2.0" /></a>
  <a href="rust-toolchain.toml"><img src="https://img.shields.io/badge/rust-1.99.1-orange.svg?logo=rust" alt="Rust 1.99.1" /></a>
  <a href="https://discord.gg/J5nfPHqyBr"><img src="https://img.shields.io/badge/Discord-join-5865F2.svg?logo=discord&logoColor=white" alt="Discord" /></a>
</p>

Pick a function, and the analyzer tells you what it calls, what those functions call, and so on down. It uses a real compiler front end for
each language, and where it can, it keeps track of the values each caller passes in.

Here `emit` calls `w.write()`, and two callers hand it two different writers:

```ts
function emit(w: Writer) {
  w.write();
}

function read_json() {
  const w = new JsonWriter();
  emit(w);
}

function read_csv() {
  const w = new CsvWriter();
  emit(w);
}

function main() {
  read_json();
  read_csv();
}
```

"Go to Definition" gives one answer for `w.write()`: `Writer.write`. The call graph gives the one each caller really reaches:

```
main
  read_json
    JsonWriter
    emit
      JsonWriter.write
  read_csv
    CsvWriter
    emit
      CsvWriter.write
```

The full program is in [`scenarios/two-callers`](scenarios/two-callers/README.md), written once per language.

## Contents

- [What it does](#what-it-does)
- [Languages](#languages)
- [Quick start](#quick-start)
- [Use it as a library](#use-it-as-a-library)
- [V-NOC](#v-noc)
- [How the repo is laid out](#how-the-repo-is-laid-out)
- [Documentation](#documentation)
- [Contributing](#contributing)
- [Licence](#licence)

## What it does

Every language offers the same three things:

| | You give it | You get | Speed |
|---|---|---|---|
| **Outline** | the text of one file | every function, class and method: name, qualified name, kind, range | fast, needs only a parser |
| **Markers** | a definition and a short text | the edit that writes the text into its docstring or comment, so the definition can be found again after a rename | fast, needs only a parser |
| **Call graph** | a project folder and a function | what it calls, all the way down, as a graph, a tree or JSON | slower, loads the project |

- **It does not guess.** A call it cannot resolve is recorded as unresolved, with the reason. It is not dropped.
- **It does not touch your files.** The libraries return data and planned edits; the caller decides what to write.
- **Same input, same output.** The order never depends on a hash map.

## Languages

| Language | Built on | Outline and markers | Call graph | Follows passed values | Latest tag |
|---|---|:-:|:-:|:-:|---|
| Python | [ruff and ty](https://github.com/astral-sh/ruff) | ✅ | ✅ | ✅ | `python-v0.3.0` |
| TypeScript, JavaScript | [tsrs](https://github.com/oxc-project/tsrs) | ✅ | ✅ | ✅ | `typescript-v0.6.0` |
| Rust | [rust-analyzer](https://github.com/rust-lang/rust-analyzer) | ✅ | ✅ | planned | `rust-v0.2.0` |
| Bend | our own parser, ported from [Bend](https://github.com/bendlang/bend) | ✅ | ✅ | ✅ | `bend-v0.1.0` |

This is **pre-1.0** software: a minor version may change the Rust API. The crates are not on crates.io; depend on a git tag.

## Quick start

You need `git` and [`rustup`](https://rustup.rs). The first `cargo` command installs the right compiler by itself.

```sh
git clone https://github.com/yaredtsy/language_driver_rs
cd language_driver_rs/languages/typescript
```

There is no `Cargo.toml` at the root: each language is its own workspace, so run `cargo` inside `languages/<lang>/`. The first build of a
call graph compiles a type checker and takes a while.

**List what is in a file:**

```sh
cargo run --release -p typescript-cli -- outline ../../scenarios/two-callers/typescript/main.ts
```

**See what a function calls:** the project folder, a file in it, and the function to start from.

```sh
cargo run --release -p typescript-cli -- calls ../../scenarios/two-callers/typescript main.ts --entry main
```

The other languages work the same way with `python-cli`, `rust-cli` and `bend-cli`, each from its own folder. Useful options of `calls`:

| Option | What it does |
|---|---|
| `--graph` | print the whole graph as JSON |
| `--wire` | print the tree as JSON, with call sites; `--merged` joins repeated calls to one target |
| `--timing` | say how long each part took |
| `--depth <n>` | stop after `n` levels (TypeScript and Rust; Bend calls it `--max-depth`) |

Run a tool with no arguments to see all of its options.

## Use it as a library

Each language has a fast crate, `<lang>-syntax` (outline and markers), and a slow one, `<lang>-analysis` (call graph). Add the ones you need,
**all at the same tag**, so that Cargo builds the shared `analyzer-core` once:

```toml
[dependencies]
python-syntax = { git = "https://github.com/yaredtsy/language_driver_rs", tag = "python-v0.3.0" }
analyzer-core = { git = "https://github.com/yaredtsy/language_driver_rs", tag = "python-v0.3.0" }
```

```rust
use python_syntax::{MarkerStyle, Placement, outline, plan_marker};

const STYLE: MarkerStyle<'static> = MarkerStyle { label: "ID", placement: Placement::Docstring };

let text = "class Order:\n    def total(self):\n        return 1\n";
let outline = outline(text, STYLE);
for def in &outline.defs {
    println!("{:?} {}", def.kind, def.qualname);
}
// Class Order
// Method Order.total

// The edit that marks the method. It is planned, never applied: the caller applies it.
let edit = plan_marker(text, &outline.defs[1], "3RGJ8M2K", STYLE).unwrap();
// inserting it (`analyzer_core::edit::apply(text, &[edit])`) gives
//
//     class Order:
//         def total(self):
//             """ID: 3RGJ8M2K"""
//             return 1
```

This example is a test, so it stays true. Run it with the rest of the fast crate's tests, without compiling the type checker:

```sh
cd languages/python && cargo test -p python-syntax
```

## V-NOC

[**V-NOC**](https://github.com/yaredtsy/vnoc) is a VS Code extension and a command line that show your code as a graph and keep your notes
attached to it through renames and moves. This repo is where it gets its answers. If you want to *use* call graphs rather than build on
them, start there.

```mermaid
flowchart LR
    ext["<b>VS Code extension</b><br/>yaredtsy/vnoc"] --> core["<b>core and command line</b><br/>yaredtsy/vnoc"]
    core --> drv["<b>language drivers</b><br/>yaredtsy/vnoc, drivers/"]
    drv --> an["<b>analyzers</b><br/>this repo"]
    an --> eng["<b>engines</b><br/>ruff and ty, tsrs, rust-analyzer"]
```

Despite the name, the driver programs live in V-NOC. The analyzers here know nothing about V-NOC, so any tool can use them.

## How the repo is laid out

| Folder | What is in it |
|---|---|
| [`core/`](core) | what the languages share: the graph, the tree renderer, the solver, the test kit. No engine |
| [`languages/`](languages) | one Cargo workspace per language, with its crates, its docs and its pinned engine (`ENGINE.md`) |
| [`scenarios/`](scenarios) | the same small program in each language, with the tree it must give |
| [`scripts/`](scripts) | run every check, add a language |
| [`docs/`](docs/README.md) | the design and the plan |

The languages are separate workspaces because their engines need different versions of the same dependencies.

## Documentation

| Language | How definitions are named | Where markers go | What the call graph draws | Engine |
|---|---|---|---|---|
| Python | [qualnames](languages/python/docs/qualnames.md) | [markers](languages/python/docs/markers.md) | | [engine](languages/python/ENGINE.md) |
| TypeScript, JavaScript | [qualnames](languages/typescript/docs/qualnames.md) | [markers](languages/typescript/docs/markers.md) | [policy](languages/typescript/docs/policy.md), [library stubs](languages/typescript/docs/stubs.md) | [engine](languages/typescript/ENGINE.md) |
| Rust | [qualnames](languages/rust/docs/qualnames.md) | [markers](languages/rust/docs/markers.md) | [policy](languages/rust/docs/policy.md) | [engine](languages/rust/ENGINE.md) |
| Bend | [qualnames](languages/bend/docs/qualnames.md) | [markers](languages/bend/docs/markers.md) | [policy](languages/bend/docs/policy.md) | [engine](languages/bend/ENGINE.md) |

The rules every language follows are in [`docs/02-tree-rules`](docs/02-tree-rules/02-the-rules.md).

## Contributing

Contributions are welcome. A small program whose call graph is wrong is one of the most useful things you can send.
[CONTRIBUTING.md](CONTRIBUTING.md) has the setup, the tests and how to add a language.

- **Bugs in a call graph, an outline or a marker:** [open an issue here](https://github.com/yaredtsy/language_driver_rs/issues).
- **Bugs in the editor or the `vnoc` command:** [open an issue in V-NOC](https://github.com/yaredtsy/vnoc/issues).
- **Questions and ideas:** join the [Discord](https://discord.gg/J5nfPHqyBr).

## Licence

Licensed under [Apache-2.0](LICENSE). The engines keep their own licences: ruff and ty are MIT, tsrs and Bend are Apache-2.0, and
rust-analyzer is MIT or Apache-2.0. [NOTICE](NOTICE) lists them.
