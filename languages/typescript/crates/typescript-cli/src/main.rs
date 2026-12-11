//! `typescript-cli`: try the analyzer by hand.
//!
//! - `outline <file> [--label <label>] [--former | --renames]`: the defs of one file; a function written inside a wrapping call (W1) ends its line with
//!   `wrappers: <callee>`. `--former` prints the outline the naming rule before `typescript-v0.5.0` gave (only the defs that rule had, with the names and parents it
//!   gave them, in the same format), and `--renames` one line `<former qualname> -> <qualname>` for each def that rule named otherwise (D79, D80), in source order.
//! - `files <dir> <file>`: which config owns `file` under `dir`, and what the loaded program holds. The tool for "why is this call unresolved":
//!   the answer is often that the file is not in the program the config describes.
//! - `stubs check <dir> <file> [--stubs <dir>]… [--no-shipped-stubs]`: reads the stub files, opens the project that owns `file` with them, and says, per file,
//!   `N rows: a matched, b idle, c broken`, each problem as `<file>:<line>:<column>: <what>`, and for each row in line order its state (`matched:` with the first
//!   declaration's `file:line`, `idle:` or `broken:` with why; a user file always, a shipped one only when broken), a line when the row loses a clash, and each
//!   sentence of the row this version does not read. Exit 1 when there is a problem, a folder or file that cannot be read, a broken row of the user's or a clash of the user's rows;
//!   a broken shipped row does not change it. A project that does not open: `<file>: <why>` on stderr, exit 1.
//! - `stubs missing <dir> <file> [--stubs <dir>]… [--no-shipped-stubs]`: opens the project and lists, most calls first, the library functions its files call that no row
//!   (shipped, or from `--stubs`) describes and whose calls are given a function or have their value used: calls, how many were given a function, how many had the value
//!   used, and `<module>: <name>` as a row would write it with the declaration's `file:line`. A module no name reaches is the declaring file's path and `(no module a row can name)`.
//!   Exit 0: it reports, nothing is wrong. A project that does not open: `<file>: <why>` on stderr, exit 1.
//! - `calls <dir> <file> [--entry <qualname> [--id <marker>]] [--depth N] [--max-contexts N] [--max-nodes N] [--graph | --wire [--merged] [--function-prefix P] [--class-prefix P]] [--timing] [--repeat N] [--precise | --engine-only] [--stubs <dir>]… [--no-shipped-stubs]`:
//!   the call tree under a def, then the breakdown of the graph (edges by kind, unresolved edges by reason). `--depth` and `--max-contexts` are a
//!   [`Budget`] (whole numbers, 0 and up): a def past it is listed and not walked, drawn `[Cut]`, and counted in the `cuts in the graph` line of the breakdown; `--depth 0` is the
//!   entry alone, on the frontier. Asking again for a cut def as the entry continues from there. `--max-nodes N` (1 and up) is the renderer's limit on the
//!   tree and the `--wire` (default 100 000, and not a budget: the graph is complete); when it cut, a `cuts in the tree` line of the breakdown says so. A qualname is not unique in a file (D15): when it
//!   matches several defs they are listed and the exit code is 2, never the first one picked; `--id` names the one that carries that marker. With no
//!   `--entry` the entry is the file's own code (the module, D32), and `--id` is a usage error: it picks among defs, and a file is one. `--wire` prints
//!   the wire (D17) instead of the tree, as JSON alone on stdout, with the prefixes the caller gives for the ids of functions and classes.
//!   `--repeat N` (1 and up, default 1) asks the same request N times in one [`Session`]: each later graph must equal the first (else exit 1), and with `--timing` a
//!   line per later request says its time and the tables it built (a warm request builds none). What is printed on stdout is the first request's.
//!   `--stubs <dir>` (repeatable) adds the rows of every `*.toml` directly in the folder, in name order, to the shipped ones; `--no-shipped-stubs` leaves the shipped ones out.
//!   A problem in a stub file is one line on stderr and the request goes on. Nothing reads a row yet (S1), so the answer is the same with or without stubs.
//!   The context layer is on (`Precision::Precise`, D64); `--engine-only` asks for the engine's resolver alone (`Precision::Default`), and `--precise` is accepted and changes nothing.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use analyzer_core::text::{Encoding, LineIndex};
use typescript_analysis::{
    Budget, Cancel, Entry, Graph, Mark, Node, Options, Precision, Project, RenderOptions, Session,
    Status, StubProblem, StubState, Stubs, WireOptions, WireStyle, breakdown, render, to_text,
    wire,
};
use typescript_syntax::{Dialect, MarkerStyle, former_names, outline};

const USAGE: &str = "usage: typescript-cli outline <file> [--label <label>] [--former | --renames]
       typescript-cli files <dir> <file>
       typescript-cli calls <dir> <file> [--entry <qualname> [--id <marker>]] [--depth <n>] [--max-contexts <n>] [--max-nodes <n>] [--graph | --wire [--merged] [--function-prefix <p>] [--class-prefix <p>]] [--timing] [--repeat <n>] [--precise | --engine-only] [--stubs <dir>]… [--no-shipped-stubs] [--label <label>]
       typescript-cli stubs check <dir> <file> [--stubs <dir>]… [--no-shipped-stubs]
       typescript-cli stubs missing <dir> <file> [--stubs <dir>]… [--no-shipped-stubs]
  --former prints the outline the naming rule before typescript-v0.5.0 gave; --renames prints `former -> new` for each def that rule named otherwise.
  --depth and --max-contexts are the solver's budget: a def past it is listed and not walked, drawn [Cut] and counted in the breakdown's `cuts in the graph` line.
  --max-nodes is the renderer's limit on the tree or the wire (default 100000): the graph is complete, and a line says when the drawing was cut.
  --repeat asks the same request <n> times in one session (default 1): what is printed is the first answer, and with --timing a line per later request says its time and tables.
  The context layer is on unless asked otherwise (Precision::Precise, D64). --precise is accepted and changes nothing.
  --stubs adds the rows of every *.toml directly in a folder (name order, folders in the order given) to the shipped ones; --no-shipped-stubs leaves those out.
  stubs check opens the project and says per file how many rows matched, are idle or broken, then each row's state (a user file always, a shipped one when broken), each problem, a clash,
  and each sentence this version does not read; exit 1 on a problem, an unreadable path, a broken row of the user's, a clash of the user's rows, or a project that does not open.
  stubs missing lists the library functions the project calls that no row describes and whose calls are given a function or have their value used, most calls first; exit 0.
  --engine-only asks for the engine's resolver alone (Precision::Default): what every release before the first tag with the layer gave.";

/// Remove `--name value` from `args` and return the value.
fn take_value(args: &mut Vec<String>, name: &str) -> Option<String> {
    let at = args.iter().position(|a| a == name)?;
    if at + 1 >= args.len() {
        return None;
    }
    let value = args.remove(at + 1);
    args.remove(at);
    Some(value)
}

/// Remove `--name N` from `args` and return `N`, a whole number of at least `min`: `Ok(None)` when the flag is not there, an `Err` (what to tell the
/// person) when it has no value or the value is not one (`-1`, `x`, `1.5`, a number past `u32`, a number under `min`).
fn take_count(args: &mut Vec<String>, name: &str, min: u32) -> Result<Option<u32>, String> {
    if !args.iter().any(|a| a == name) {
        return Ok(None);
    }
    let needs = format!("{name} needs a whole number, {min} or more");
    let Some(value) = take_value(args, name) else {
        return Err(needs);
    };
    match value.parse::<u32>() {
        Ok(n) if n >= min => Ok(Some(n)),
        _ => Err(format!("{needs}, not `{value}`")),
    }
}

/// Remove `--name` from `args`; whether it was there.
fn take_flag(args: &mut Vec<String>, name: &str) -> bool {
    let before = args.len();
    args.retain(|a| a != name);
    args.len() != before
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let label = take_value(&mut args, "--label").unwrap_or_else(|| "ID".to_owned());
    let entry = take_value(&mut args, "--entry");
    let id = take_value(&mut args, "--id");
    let graph = take_flag(&mut args, "--graph");
    let wire = take_flag(&mut args, "--wire");
    let merged = take_flag(&mut args, "--merged");
    let function_prefix = take_value(&mut args, "--function-prefix");
    let class_prefix = take_value(&mut args, "--class-prefix");
    let former = take_flag(&mut args, "--former");
    let renames = take_flag(&mut args, "--renames");
    let timing = take_flag(&mut args, "--timing");
    let precise = take_flag(&mut args, "--precise");
    let engine_only = take_flag(&mut args, "--engine-only");
    let no_shipped_stubs = take_flag(&mut args, "--no-shipped-stubs");
    let mut stub_dirs = Vec::new();
    while let Some(dir) = take_value(&mut args, "--stubs") {
        stub_dirs.push(dir);
    }
    let (depth, max_contexts, max_nodes, repeat) = match (
        take_count(&mut args, "--depth", 0),
        take_count(&mut args, "--max-contexts", 0),
        take_count(&mut args, "--max-nodes", 1),
        take_count(&mut args, "--repeat", 1),
    ) {
        (Ok(depth), Ok(max_contexts), Ok(max_nodes), Ok(repeat)) => {
            (depth, max_contexts, max_nodes, repeat.unwrap_or(1))
        }
        (Err(message), _, _, _)
        | (_, Err(message), _, _)
        | (_, _, Err(message), _)
        | (_, _, _, Err(message)) => {
            eprintln!("{message}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        // the one place that says which commands take the stub flags: `calls`, `stubs check` and `stubs missing`; any other command refuses them
        [command, ..]
            if (no_shipped_stubs || !stub_dirs.is_empty())
                && !(*command == "calls"
                    || (*command == "stubs"
                        && args.get(1).is_some_and(|a| a == "check" || a == "missing"))) =>
        {
            eprintln!(
                "--stubs and --no-shipped-stubs belong to `calls`, `stubs check` and `stubs missing`\n{USAGE}"
            );
            ExitCode::from(2)
        }
        ["outline", _] if former && renames => {
            eprintln!("--former and --renames are two outputs\n{USAGE}");
            ExitCode::from(2)
        }
        ["outline", path] => {
            let view = match (former, renames) {
                (true, _) => OutlineView::Former,
                (_, true) => OutlineView::Renames,
                _ => OutlineView::Current,
            };
            print_outline(path, &label, view)
        }
        _ if former || renames => {
            eprintln!("--former and --renames belong to `outline`\n{USAGE}");
            ExitCode::from(2)
        }
        ["stubs", "missing", dir, file] => {
            missing_stubs(Path::new(dir), file, &stub_dirs, no_shipped_stubs)
        }
        ["stubs", "check", dir, file] => {
            check_stubs(Path::new(dir), file, &stub_dirs, no_shipped_stubs)
        }
        ["files", dir, file] => print_files(Path::new(dir), Path::new(file)),
        ["calls", _, _] if precise && engine_only => {
            eprintln!("--precise and --engine-only ask for opposite things\n{USAGE}");
            ExitCode::from(2)
        }
        ["calls", dir, file]
            if (graph && wire)
                || (!wire && (merged || function_prefix.is_some() || class_prefix.is_some())) =>
        {
            eprintln!(
                "--graph and --wire are two outputs, and --merged and the prefixes belong to --wire\n{USAGE}"
            );
            ExitCode::from(2)
        }
        ["calls", _, _] if graph && max_nodes.is_some() => {
            eprintln!(
                "--max-nodes limits the tree and the wire; --graph prints the graph, which it does not touch\n{USAGE}"
            );
            ExitCode::from(2)
        }
        ["calls", _, _] if entry.is_none() && id.is_some() => {
            eprintln!(
                "--id picks among the defs that --entry names; without --entry the entry is the file\n{USAGE}"
            );
            ExitCode::from(2)
        }
        ["calls", dir, file] => print_calls(
            Path::new(dir),
            file,
            &Calls {
                entry: entry.as_deref(),
                id: id.as_deref(),
                label,
                graph,
                wire: wire.then(|| WireStyle {
                    function_prefix: function_prefix.unwrap_or_default(),
                    class_prefix: class_prefix.unwrap_or_default(),
                }),
                merged,
                timing,
                repeat,
                engine_only,
                stub_dirs: &stub_dirs,
                no_shipped_stubs,
                budget: Budget::new(depth, max_contexts),
                max_nodes,
            },
        ),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// A stub file the CLI read: where it was, as written, and its text.
struct StubText {
    origin: String,
    text: String,
}

/// The name printed for a stub file: the folder as the user typed it (a trailing `/` or `\` trimmed), `/`, the file name.
/// `PathBuf::join` would use the platform's separator, so the same command would print differently on Windows.
fn stub_file_name(dir: &str, path: &Path) -> String {
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    format!("{}/{file}", dir.trim_end_matches(['/', '\\']))
}

/// What the folders given with `--stubs` held: the files that could be read, in order, and a message for each path that could not.
fn read_stub_folders(dirs: &[String]) -> (Vec<StubText>, Vec<String>) {
    let mut files = Vec::new();
    let mut unreadable = Vec::new();
    for dir in dirs {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) => {
                unreadable.push(format!("cannot read {dir}: {e}"));
                continue;
            }
        };
        let mut paths: Vec<PathBuf> = Vec::new();
        for entry in entries {
            match entry {
                Ok(entry) => {
                    let path = entry.path();
                    if path.extension().is_some_and(|e| e == "toml") && path.is_file() {
                        paths.push(path);
                    }
                }
                Err(e) => unreadable.push(format!("cannot read {dir}: {e}")),
            }
        }
        // name order, whatever order the disk lists them in (same input, same output)
        paths.sort();
        for path in paths {
            let name = stub_file_name(dir, &path);
            match std::fs::read_to_string(&path) {
                Ok(text) => files.push(StubText { origin: name, text }),
                Err(e) => unreadable.push(format!("cannot read {name}: {e}")),
            }
        }
    }
    (files, unreadable)
}

/// The stubs `--stubs` and `--no-shipped-stubs` ask for, the files read, the problems in them, and the paths that could not be read.
fn load_stubs(dirs: &[String], no_shipped: bool) -> Loaded {
    let (files, unreadable) = read_stub_folders(dirs);
    let base = if no_shipped {
        Stubs::none()
    } else {
        Stubs::shipped()
    };
    let texts: Vec<(&str, &str)> = files
        .iter()
        .map(|f| (f.origin.as_str(), f.text.as_str()))
        .collect();
    let (stubs, problems) = base.with(&texts);
    Loaded {
        stubs,
        problems,
        unreadable,
        files,
    }
}

struct Loaded {
    stubs: Stubs,
    problems: Vec<StubProblem>,
    unreadable: Vec<String>,
    files: Vec<StubText>,
}

/// `<file>:<line>:<column>: <what>`.
fn problem_line(problem: &StubProblem) -> String {
    format!(
        "{}:{}:{}: {}",
        problem.origin, problem.line, problem.column, problem.what
    )
}

/// `stubs check`: opens the project (with the stubs `calls` would build) and says what each row found in it. Exit 1 when a file has a problem, a path could not be
/// read, a row of the user's is broken or two rows name one declaration; a broken shipped row is printed and changes nothing (it is ours to fix).
/// A project that does not open prints `<file>: <why>` on stderr and exits 1, as `calls` does.
fn check_stubs(dir: &Path, file: &str, dirs: &[String], no_shipped: bool) -> ExitCode {
    let loaded = load_stubs(dirs, no_shipped);
    for message in &loaded.unreadable {
        eprintln!("{message}");
    }
    let project = match Project::open_with(dir, Path::new(file), loaded.stubs) {
        Ok(project) => project,
        Err(e) => {
            eprintln!("{file}: {e}");
            return ExitCode::from(1);
        }
    };
    let report = project.stubs_report();
    // the shipped files first (the report lists them first), then the user's in the order they were read: a file with no row is not in the report
    let shipped = report.files.iter().filter(|f| f.shipped);
    let mine = loaded.files.iter().map(|f| f.origin.as_str());
    let mut names: Vec<(&str, bool)> = shipped.map(|f| (f.origin.as_str(), true)).collect();
    names.extend(mine.map(|o| (o, false)));
    let mut failed = !loaded.problems.is_empty() || !loaded.unreadable.is_empty();
    for (origin, is_shipped) in names {
        let found = report
            .files
            .iter()
            .find(|f| f.origin == origin && f.shipped == is_shipped);
        let rows = found.map_or(&[][..], |f| &f.rows[..]);
        let count =
            |wanted: fn(&StubState) -> bool| rows.iter().filter(|r| wanted(&r.state)).count();
        let (matched, idle, broken) = (
            count(|s| matches!(s, StubState::Matched { .. })),
            count(|s| matches!(s, StubState::Idle { .. })),
            count(|s| matches!(s, StubState::Broken { .. })),
        );
        let marker = if is_shipped { " (shipped)" } else { "" };
        println!(
            "{origin}{marker}: {} {}: {matched} matched, {idle} idle, {broken} broken",
            rows.len(),
            if rows.len() == 1 { "row" } else { "rows" }
        );
        if !is_shipped && broken > 0 {
            failed = true;
        }
        for problem in loaded.problems.iter().filter(|p| p.origin == origin) {
            println!("{}", problem_line(problem));
        }
        for row in rows {
            // a shipped file has many idle rows and they are not the user's to fix: only a broken one is said
            let said = match &row.state {
                StubState::Matched { declarations } if !is_shipped => {
                    let Some((file, line)) = declarations.first() else {
                        continue;
                    };
                    let more = if declarations.len() > 1 {
                        format!(" ({} declarations)", declarations.len())
                    } else {
                        String::new()
                    };
                    Some(format!("matched: {file}:{line}{more}"))
                }
                StubState::Idle { why } if !is_shipped => Some(format!("idle: {why}")),
                StubState::Broken { why } => Some(format!("broken: {why}")),
                _ => None,
            };
            if let Some(said) = said {
                println!("{origin}:{}: {}: {said}", row.line, row.name);
            }
            for clash in &report.clashes {
                let [winner, losers @ ..] = &clash.rows[..] else {
                    continue;
                };
                if losers.iter().any(|(f, l)| f == origin && *l == row.line) {
                    // a clash of shipped rows is ours to fix, like a broken shipped row: printed, and the exit code stays
                    failed |= !clash.shipped;
                    println!(
                        "{origin}:{}: {}: clashes with {}:{} on {}:{}; that row is used",
                        row.line,
                        row.name,
                        winner.0,
                        winner.1,
                        clash.declaration.0,
                        clash.declaration.1
                    );
                }
            }
            for unread in &row.unread {
                match unread {
                    Some(sentence) => println!(
                        "{origin}:{}: {}: \"{sentence}\" read; not used by this version",
                        row.line, row.name
                    ),
                    None => println!(
                        "{origin}:{}: {}: no sentence; not used by this version",
                        row.line, row.name
                    ),
                }
            }
        }
    }
    if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// `stubs missing`: the library functions the project calls with no row and class 3, that are given a function or have their value used (S2 step 6). Exit 0.
fn missing_stubs(dir: &Path, file: &str, dirs: &[String], no_shipped: bool) -> ExitCode {
    let loaded = load_stubs(dirs, no_shipped);
    for message in &loaded.unreadable {
        eprintln!("{message}");
    }
    for problem in &loaded.problems {
        eprintln!("{}", problem_line(problem));
    }
    let project = match Project::open_with(dir, Path::new(file), loaded.stubs) {
        Ok(project) => project,
        Err(e) => {
            eprintln!("{file}: {e}");
            return ExitCode::from(1);
        }
    };
    let missing = project.stubs_missing();
    if missing.is_empty() {
        println!("no library function is missing a row");
        return ExitCode::SUCCESS;
    }
    let spelled: Vec<String> = missing
        .iter()
        .map(|m| format!("{}: {}", m.module, m.name))
        .collect();
    let width = spelled.iter().map(String::len).max().unwrap_or(0);
    println!(" sites  given a function  value used  library function");
    for (m, spelled) in missing.iter().zip(&spelled) {
        let place = if m.no_module {
            "(no module a row can name)".to_owned()
        } else {
            format!("({}:{})", m.declaration.0, m.declaration.1)
        };
        println!(
            "{:>6}  {:>16}  {:>10}  {spelled:<width$}  {place}",
            m.sites, m.given_function, m.value_used
        );
    }
    ExitCode::SUCCESS
}

/// What `calls` was asked.
struct Calls<'a> {
    /// The qualname of a def; `None` is the file's own code.
    entry: Option<&'a str>,
    id: Option<&'a str>,
    label: String,
    graph: bool,
    /// `Some`: print the wire, with these prefixes.
    wire: Option<WireStyle>,
    merged: bool,
    timing: bool,
    /// `--repeat`: how many times the request is asked of the one session (1 or more).
    repeat: u32,
    /// `--engine-only`: the engine's resolver alone (`Precision::Default`). Without it the request uses `Options`' default precision (the layer on).
    engine_only: bool,
    /// `--stubs`, in the order given, and `--no-shipped-stubs`.
    stub_dirs: &'a [String],
    no_shipped_stubs: bool,
    /// `Budget::default()` (no limit) when neither `--depth` nor `--max-contexts` was given.
    budget: Budget,
    /// The renderer's limit on the tree and the wire; `None` keeps `RenderOptions`' default.
    max_nodes: Option<u32>,
}

fn print_calls(dir: &Path, file: &str, ask: &Calls<'_>) -> ExitCode {
    let started = std::time::Instant::now();
    // The label lives for the whole run of a one-shot program, which is what `Options` asks of a marker style.
    let label: &'static str = Box::leak(ask.label.clone().into_boxed_str());
    let style = MarkerStyle::docstring(label);
    // A session even for one request: it is the call that takes a budget, and with none its graph is `call_graph`'s.
    let mut options = Options::new(style);
    if ask.engine_only {
        options.precision = Precision::Default;
    }
    let loaded = load_stubs(ask.stub_dirs, ask.no_shipped_stubs);
    for message in &loaded.unreadable {
        eprintln!("{message}");
    }
    for problem in &loaded.problems {
        eprintln!("{}", problem_line(problem));
    }
    let session = match Session::open_with(dir, Path::new(file), options, loaded.stubs) {
        Ok(session) => session,
        Err(e) => {
            eprintln!("{file}: {e}");
            return ExitCode::from(1);
        }
    };
    let opened = started.elapsed();
    let Some(project) = session.project() else {
        eprintln!("{file}: the session has no program");
        return ExitCode::from(1);
    };
    let entry = match ask.entry {
        Some(qualname) => match choose_def(project, dir, file, qualname, ask.id, style) {
            Ok(entry) => entry,
            Err(code) => return code,
        },
        None => Entry::File,
    };
    let solving = std::time::Instant::now();
    let tables_before = session.tables_built();
    let Some(graph) = session.graph(file, &entry, &ask.budget, &Cancel::new()) else {
        match ask.entry {
            Some(qualname) => eprintln!("{file}: no def `{qualname}`"),
            None => eprintln!("{file}: {NOT_PROJECT_CODE}"),
        }
        return ExitCode::from(1);
    };
    let tables = session.tables_built() - tables_before;
    let mut render_options = RenderOptions::default();
    if let Some(max_nodes) = ask.max_nodes {
        render_options.max_nodes = max_nodes;
    }
    // The tree is drawn once here: the text prints it, and in the wire case it is only looked at (the wire draws its own) to see whether the renderer cut.
    let (tree, renderer_cut) = if ask.graph {
        (None, false)
    } else {
        let tree = render(&graph, &graph.entries[0], &render_options);
        let cut = cut_by_renderer(&tree, &graph);
        (ask.wire.is_none().then_some(tree), cut)
    };
    // read here, after the drawing, as it always was: the first request's time
    let graph_ms = solving.elapsed().as_millis();
    // `--repeat`: the same request again on the same session, now warm. Each answer must be the first's; the time and the tables are said below, after the
    // first request's line.
    let mut again = Vec::new();
    for request in 2..=ask.repeat {
        let started = std::time::Instant::now();
        let tables_before = session.tables_built();
        let later = session.graph(file, &entry, &ask.budget, &Cancel::new());
        again.push((
            request,
            started.elapsed().as_millis(),
            session.tables_built() - tables_before,
        ));
        if later.as_ref() != Some(&graph) {
            eprintln!("typescript-cli: request {request} gave another graph");
            return ExitCode::from(1);
        }
    }
    if ask.timing {
        eprintln!(
            "open {} ms, graph {} ms{}{}{}",
            opened.as_millis(),
            graph_ms,
            // the tables this request built, said only when it built some: with `--engine-only` none, so that line is as it was
            if tables > 0 {
                format!(", tables {tables}")
            } else {
                String::new()
            },
            // each said only when there is one, so a request with no budget and a tree that fits prints what it did
            if graph.stats.frontier > 0 {
                format!(", frontier {}", graph.stats.frontier)
            } else {
                String::new()
            },
            if renderer_cut {
                format!(", tree cut at {} nodes", render_options.max_nodes)
            } else {
                String::new()
            }
        );
        for (request, ms, tables) in again {
            eprintln!("again {request}: graph {ms} ms, tables {tables}");
        }
    }
    // `Breakdown` has no field for the renderer's cut (it is the drawing's, not the graph's), so its line is added here, right after the breakdown's
    // `cuts in the graph` line, which is its last: said only when there is one, so a tree that fits prints what it did.
    let mut summary = breakdown(&graph).to_string();
    if renderer_cut {
        let graph_cut = graph.stats.frontier > 0 || !graph.stats.cuts.is_empty();
        summary.push_str(&format!(
            "  cuts in the tree: at {} nodes (--max-nodes); the graph {}\n",
            render_options.max_nodes,
            if graph_cut {
                "has its own cuts, above"
            } else {
                "is complete"
            }
        ));
    }
    if let Some(style) = &ask.wire {
        // the wire alone on stdout: JSON, so it can be read as it is; the breakdown goes to stderr
        let options = WireOptions::new(style.clone(), ask.merged, render_options);
        let frame = wire(&graph, &graph.entries[0], project, &options);
        match serde_json::to_string_pretty(&frame) {
            Ok(json) => println!("{json}"),
            Err(e) => {
                eprintln!("{file}: the wire cannot be written: {e}");
                return ExitCode::from(1);
            }
        }
        eprint!("{summary}");
    } else if ask.graph {
        // the graph on stdout and nothing else, so it can be read as it is; the breakdown goes to stderr
        println!("{graph:#?}");
        eprint!("{summary}");
    } else {
        print!(
            "{}",
            to_text(&tree.expect("the tree was drawn: this is not --wire or --graph"))
        );
        println!();
        print!("{summary}");
    }
    ExitCode::SUCCESS
}

/// Whether the renderer left nodes out because of `max_nodes`: a node marked `Cut` that no `Frontier` context stands behind (that one is the solver's
/// budget, drawn `Cut` too). The renderer returns no count, and the CLI sets no other renderer limit (`max_depth` marks `Cut` the same way), so this is
/// what it left. Walks with a stack: a tree can be 100 000 deep.
fn cut_by_renderer(tree: &Node, graph: &Graph) -> bool {
    let mut pending = vec![tree];
    while let Some(node) = pending.pop() {
        let on_frontier = node.contexts.iter().any(|id| {
            graph
                .context(id)
                .is_some_and(|c| c.status == Status::Frontier)
        });
        if node.marks.contains(&Mark::Cut) && !on_frontier {
            return true;
        }
        pending.extend(&node.children);
    }
    false
}

/// `line:column`, 1-based, in UTF-16 units, as an editor shows them.
fn line_and_column(text: &str, lines: &LineIndex, offset: u32) -> String {
    lines.position(text, offset, Encoding::Utf16).map_or_else(
        || "?".to_owned(),
        |p| format!("{}:{}", p.line + 1, p.column + 1),
    )
}

/// The def of `file` that owns the marker `id` (D34 rule 1: the first in source order that carries the text), with where it is: from the outline alone,
/// which reports the marker on every def that carries it. `None` when the file cannot be read as code or no def carries it.
fn owner_of(
    dir: &Path,
    file: &str,
    id: &str,
    style: MarkerStyle<'static>,
) -> Option<(String, String)> {
    let text = std::fs::read_to_string(dir.join(file)).ok()?;
    let found = outline(&text, Dialect::from_path(file)?, style);
    let owner = found
        .defs
        .iter()
        .filter(|def| def.marker.as_deref() == Some(id))
        .min_by_key(|def| def.range.start)?;
    let lines = LineIndex::new(&text);
    Some((
        owner.qualname.clone(),
        line_and_column(&text, &lines, owner.range.start),
    ))
}

const NOT_PROJECT_CODE: &str = "not project code (in node_modules, a declaration file, outside the root) or not a TypeScript or JavaScript file the project holds";

/// The def `qualname` names in `file`, as an entry: the one `id` picks, or the only one. A message and the exit code when there is none, or several (D15).
fn choose_def<'a>(
    project: &Project,
    dir: &Path,
    file: &str,
    qualname: &'a str,
    id: Option<&str>,
    style: MarkerStyle<'static>,
) -> Result<Entry<'a>, ExitCode> {
    let label = style.label;
    let Some(matches) = project.defs_named(file, qualname, style) else {
        eprintln!("{file}: {NOT_PROJECT_CODE}");
        return Err(ExitCode::from(1));
    };
    let chosen = match (id, matches.as_slice()) {
        (_, []) => {
            eprintln!("{file}: no def named `{qualname}`");
            return Err(ExitCode::from(1));
        }
        // the def that owns the marker (D34): a def that carries the same text without owning it has another id, so it is not what `--id` names
        (Some(id), _) => match matches
            .iter()
            .find(|m| m.owns_marker && m.marker.as_deref() == Some(id))
        {
            Some(found) => found,
            None if matches.iter().any(|m| m.marker.as_deref() == Some(id)) => {
                eprintln!("{file}: no def `{qualname}` owns {label}: {id}");
                match owner_of(dir, file, id, style) {
                    Some((owner, at)) => eprintln!(
                        "  `{owner}` at {at} owns it, and `{qualname}` is named by where it is"
                    ),
                    None => eprintln!("  another def of the file owns it"),
                }
                return Err(ExitCode::from(1));
            }
            None => {
                eprintln!("{file}: no def `{qualname}` carries {label}: {id}");
                return Err(ExitCode::from(1));
            }
        },
        (None, [only]) => only,
        (None, _) => {
            // D15: a qualname is not unique; the person says which, by the marker, and the first is never picked
            let text = std::fs::read_to_string(dir.join(file)).unwrap_or_default();
            let lines = LineIndex::new(&text);
            eprintln!(
                "{file}: `{qualname}` matches {} defs; pick one with --id <marker>:",
                matches.len()
            );
            for m in &matches {
                let at = line_and_column(&text, &lines, m.range.start);
                let marker = m
                    .marker
                    .as_ref()
                    .map_or_else(|| "no marker".to_owned(), |m| format!("{label}: {m}"));
                eprintln!("  #{}  {:?}  {at}  {marker}", m.occurrence, m.kind);
            }
            return Err(ExitCode::from(2));
        }
    };
    Ok(Entry::Def {
        qualname,
        occurrence: chosen.occurrence,
    })
}

/// The config that was chosen, then the program: project files, the repo's declaration files, and what a reload watches.
fn print_files(dir: &Path, file: &Path) -> ExitCode {
    let project = match Project::open(dir, file) {
        Ok(project) => project,
        Err(e) => {
            eprintln!("{}: {e}", file.display());
            return ExitCode::from(1);
        }
    };
    println!(
        "config: {}",
        project.config_file().unwrap_or("(inferred project)")
    );
    for (title, lines) in [
        ("files", project.files()),
        ("declaration files", project.declaration_files()),
        ("environment inputs", project.environment_inputs()),
    ] {
        println!("{title} ({}):", lines.len());
        for line in lines {
            println!("  {line}");
        }
    }
    ExitCode::SUCCESS
}

/// Which outline `outline <file>` prints.
#[derive(Clone, Copy)]
enum OutlineView {
    /// The defs as they are, a wrapped function with `wrappers: …` at the end of its line.
    Current,
    /// The outline the naming rule before `typescript-v0.5.0` gave: only the defs that rule had, with its names and parents.
    Former,
    /// `<former qualname> -> <qualname>` for each def that rule named otherwise.
    Renames,
}

fn print_outline(path: &str, label: &str, view: OutlineView) -> ExitCode {
    let Some(dialect) = Dialect::from_path(path) else {
        eprintln!("{path}: not a .ts .tsx .js .jsx .mts .cts .mjs .cjs file");
        return ExitCode::from(2);
    };
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("{path}: {e}");
            return ExitCode::from(1);
        }
    };
    let lines = LineIndex::new(&text);
    // 1-based line:column in UTF-16 units, as an editor shows them
    let at = |offset| {
        lines.position(&text, offset, Encoding::Utf16).map_or_else(
            || "?".to_owned(),
            |p| format!("{}:{}", p.line + 1, p.column + 1),
        )
    };
    // the label is a parameter of the analyzer; the command line gives it (default "ID")
    let style = MarkerStyle::docstring(label);
    let result = outline(&text, dialect, style);
    // each def's name and parent in the view asked for; `None` for a def the view does not show
    let former = former_names(&text, dialect, style);
    let mut shown: Vec<Option<(&str, Option<usize>)>> = result
        .defs
        .iter()
        .map(|def| Some((def.qualname.as_str(), def.parent)))
        .collect();
    if !matches!(view, OutlineView::Current) {
        shown.fill(None);
        for f in &former {
            shown[f.def] = Some((f.qualname.as_str(), f.parent));
        }
    }
    if matches!(view, OutlineView::Renames) {
        for f in &former {
            let now = &result.defs[f.def].qualname;
            if *now != f.qualname {
                println!("{} -> {now}", f.qualname);
            }
        }
        return ExitCode::SUCCESS;
    }
    for (i, def) in result.defs.iter().enumerate() {
        let Some((qualname, _)) = shown[i] else {
            continue;
        };
        let depth = std::iter::successors(shown[i].and_then(|(_, p)| p), |&p| {
            shown[p].and_then(|(_, parent)| parent)
        })
        .count();
        let flag = if def.syntax_error {
            "  SYNTAX-ERROR"
        } else {
            ""
        };
        // a qualname is not unique in a file: the marker is what tells two defs of one name apart
        let marker = def
            .marker
            .as_ref()
            .map_or_else(String::new, |m| format!("  {label}: {m}"));
        let wrappers = if def.wrappers.is_empty() || matches!(view, OutlineView::Former) {
            String::new()
        } else {
            format!("  wrappers: {}", def.wrappers.join(", "))
        };
        println!(
            "{}{:?} {}  {}-{}{marker}{flag}{wrappers}",
            "  ".repeat(depth),
            def.kind,
            qualname,
            at(def.range.start),
            at(def.range.end)
        );
    }
    for e in &result.syntax_errors {
        println!("syntax error {}: {}", at(e.range.start), e.message);
    }
    ExitCode::SUCCESS
}
