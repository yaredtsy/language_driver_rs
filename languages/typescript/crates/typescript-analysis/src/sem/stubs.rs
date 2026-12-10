//! What the stub rows say about this program's libraries (S2 step 1): each row is matched to the declarations it names, once per loaded program.
//!
//! This is the one file of the crate that knows both a row (`crate::stubs`) and the engine. A declaration is identified by its node (`P<Node>`), which lives
//! exactly as long as the `Sem`; nothing of it leaves `sem` (rule 4): what `stubs check` will print is owned strings and numbers.
//!
//! Nothing in a request asks for this table yet (W2 and S2 step 3 do), so the items are dead code outside the tests until then.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "asked by S2 step 3 (`row_at`) and by `stubs check`"
    )
)]

use std::collections::{BTreeMap, HashMap, HashSet};

use tsrs_ast::{self as ast, Kind, Node, SourceFile, Symbol, SymbolFlags};
use tsrs_checker::{Checker, SignatureKind, TypeFlags};
use tsrs_compiler::CompilerHost;
use tsrs_core::{P, RESOLUTION_MODE_ESM};
use tsrs_module::{ResolutionHost, ResolverOptions};
use tsrs_vfs::FS;

use super::collect::unwrap_expression;
use super::project::relative_to;
use super::resolve::symbol_of_callee;
use super::view::{CallOrNew, ElementAccess, TaggedTemplate, tag_name_of};
use super::{File, Sem};
use crate::stubs::{
    Base, Flow, Place, Plain, Row, Sentence, Source, StubClash, StubFile, StubReport, StubRow,
    StubState, Stubs, TargetKind, Wraps,
};
use std::marker::PhantomData;

/// What a row's `module` names in this program.
#[derive(Clone, Copy)]
pub(super) enum Module {
    /// The bundled libraries: a global has no module.
    Bundled,
    /// A file that is a module.
    File(P<SourceFile>),
    /// `declare module "x" { … }`.
    Ambient(P<Symbol>),
}

impl Module {
    /// The symbol whose exports are the module's names; none for the bundled libraries.
    pub(super) fn symbol(self) -> Option<P<Symbol>> {
        match self {
            Module::Bundled => None,
            Module::File(file) => file.symbol(),
            Module::Ambient(symbol) => Some(symbol),
        }
    }
}

/// The module name of the bundled libraries: matched by a later step (a global has no module to resolve).
const BUNDLED: &str = "typescript:lib";

/// The winning rows of one declaration and one count of `()`, one per level: a user row beats a shipped one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Winner {
    pub(crate) user: Option<u32>,
    pub(crate) shipped: Option<u32>,
}

impl Winner {
    /// The row that is the answer: the user's, else the shipped one.
    pub(crate) fn row(self) -> Option<u32> {
        self.user.or(self.shipped)
    }
}

/// Where a row was matched, or why it was not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RowState {
    /// The declarations it names: file (relative to the root, or as the engine spells it outside the root) and 1-based line, sorted.
    Matched(Vec<(String, u32)>),
    /// The library the row is about is not in this program, and why.
    Idle(String),
    /// The row names something its library does not have, and what.
    Broken(String),
}

/// Two rows of one level that name one declaration with one count of `()`: the first by (file, line) is used, the others are kept here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Clash {
    /// The declaration: file and line, as in `RowState::Matched`.
    pub(crate) declaration: (String, u32),
    pub(crate) calls: u32,
    /// Both rows are shipped ones (our bug) or both the user's.
    pub(crate) shipped: bool,
    /// An index into `Stubs::rows()`.
    pub(crate) winner: u32,
    /// Indexes into `Stubs::rows()`, in the order of (file, line).
    pub(crate) losers: Vec<u32>,
}

/// The row that describes a call: one that is written, or a class read from the declared signature (not a `Row`: it has no target and no origin).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowRef {
    /// An index into `Stubs::rows()`.
    Written(u32),
    Derived(Derived),
}

/// The classes of a wrapper that no row describes (spike A, `engine/14-wrapped.md`). Class 3, "anything else", is no value: the call keeps the `NoRow` it had.
/// Class R waits for S3 (06 point 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Derived {
    /// Class 1: `<T>(f: T): T`.
    Identity,
    /// Class 2: the parameter and the return type are functions with the same parameters.
    SameParameters,
}

impl Derived {
    /// The class's one sentence, built from the model types (nothing is parsed from text at a call).
    pub(crate) fn sentence(self) -> Sentence {
        let place = |plain| Place {
            base: Base::Plain(plain),
            steps: Vec::new(),
        };
        match self {
            // `arg0 -> return`
            Derived::Identity => Sentence::Flow(Flow {
                from: place(Plain::Arg(0)),
                to: place(Plain::Return),
            }),
            // `return wraps arg0`
            Derived::SameParameters => Sentence::Wraps(Wraps {
                outer: place(Plain::Return),
                inner: place(Plain::Arg(0)),
            }),
        }
    }
}

/// Why a site has no written row. W2 counts these; step 4 turns some of `NotDescribed` into a derived class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoRow {
    /// A `new`: no row is about a construct (decided point 8).
    Construct,
    /// The node is not a call, a JSX element or a tagged template.
    NotASite,
    /// The base of the call is not a name the checker gives a symbol for (a computed key, a call result in parentheses with something else).
    NotAName,
    /// The base has a symbol and no declaration: the library is not installed.
    NoDeclaration,
    /// A declaration of the base is in project code: a stub describes libraries only.
    ProjectName,
    /// A library name that no row is about, with this number of `()`.
    NotDescribed,
}

/// What the rows say about this program's libraries. Built once per loaded program, on first use (`Sem::matched`).
pub(crate) struct Matched {
    /// (declaration, number of `()`) → the winning rows. Only asked "is it in" (`winner`), never walked to make output (rule 9).
    by_declaration: HashMap<(P<Node>, u32), Winner>,
    /// One per row, in the order of `Stubs::rows()`. A `[[type]]` row has its state here and no entry above.
    states: Vec<RowState>,
    /// Sorted by (file, line, calls, level, winner).
    clashes: Vec<Clash>,
}

impl Matched {
    /// The winning rows of a declaration with `calls` `()` after the name.
    pub(crate) fn winner(&self, declaration: P<Node>, calls: u32) -> Option<Winner> {
        self.by_declaration.get(&(declaration, calls)).copied()
    }

    pub(crate) fn states(&self) -> &[RowState] {
        &self.states
    }

    pub(crate) fn clashes(&self) -> &[Clash] {
        &self.clashes
    }
}

/// `ResolutionHost` for the program's own file system: what an import in a project file is resolved with.
struct ProgramHost<'h>(&'h dyn CompilerHost);

impl ResolutionHost for ProgramHost<'_> {
    fn fs(&self) -> &dyn FS {
        self.0.fs()
    }
    fn get_current_directory(&self) -> &str {
        self.0.get_current_directory()
    }
}

#[cfg(test)]
thread_local! {
    /// How many times a table was built on this thread: a test that says "once" reads it before and after.
    pub(crate) static MATCHES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

impl Sem {
    /// The table of what this program's stubs (`Sem::stubs`) say about its libraries, built by the first call and kept for the life of the program. The
    /// stubs are the program's own, given once when it was opened, so there is no other set to be asked about.
    ///
    /// The checker is the caller's (one handle at a time, H1): this never asks for one.
    pub(crate) fn matched(&self, checker: &mut Checker) -> &Matched {
        // 🦀 `OnceCell` is a slot that is empty until the first `get_or_init`, which runs the closure and keeps its answer; every later call returns a
        // reference to that same answer, and the closure is not run again. Setting it needs only `&self`, which is why `Sem` can fill it from a `&self`
        // method, as `bodies` is filled behind a `RefCell`.
        self.matched.get_or_init(|| {
            #[cfg(test)]
            MATCHES.with(|n| n.set(n.get() + 1));
            self.match_stubs(checker, &self.stubs)
        })
    }

    /// What `stubs check` prints: the table of this program (`matched`, built by the first call and kept) read as owned data, with the rows of each file in
    /// line order. The checker is this method's own for the call; nothing but the table's declarations is asked of the engine, and no file text is read
    /// beyond what `place_of_node` read when the table was built.
    pub(crate) fn stub_report(&self) -> StubReport {
        let Some(mut checker) = self.checker() else {
            return StubReport::default();
        };
        let matched = self.matched(&mut checker);
        // the checker is not asked again: let go of the handle before the files of the program are walked
        drop(checker);
        let rows = self.stubs.rows();
        // 🦀 a `BTreeMap` walks its keys in order, so (source, file) puts the shipped files first and the user's by name, and nothing here depends on a hash.
        let mut files: BTreeMap<(Source, &str), StubFile> = BTreeMap::new();
        // the number of files of a package that are in the program: counted at most once for each package, however many rows are idle
        let mut package_files: HashMap<&str, u32> = HashMap::new();
        for (row, state) in rows.iter().zip(matched.states()) {
            let state = match state {
                RowState::Matched(declarations) => StubState::Matched {
                    declarations: declarations.clone(),
                },
                RowState::Broken(why) => StubState::Broken { why: why.clone() },
                RowState::Idle(why) => {
                    let package = &*row.target.package;
                    let mut why = why.clone();
                    if package != BUNDLED {
                        let count = *package_files
                            .entry(package)
                            .or_insert_with(|| self.files_of_package(package));
                        if count > 0 {
                            let (many, verb) = if count == 1 {
                                ("file", "is")
                            } else {
                                ("files", "are")
                            };
                            why.push_str(&format!(
                                "; {count} other {many} of the package \"{package}\" {verb} in this program: a row names the module that declares its function"
                            ));
                        }
                    }
                    StubState::Idle { why }
                }
            };
            let file = files
                .entry((row.origin.source, &row.origin.file))
                .or_insert_with(|| StubFile {
                    origin: row.origin.file.to_string(),
                    shipped: row.origin.source == Source::Shipped,
                    rows: Vec::new(),
                });
            file.rows.push(StubRow {
                line: row.origin.line,
                name: row.written_name(),
                state,
                unread: row.unread(),
            });
        }
        let mut files: Vec<StubFile> = files.into_values().collect();
        for file in &mut files {
            // stable, and a header's line is unique in its file: the order is the file's
            file.rows.sort_by_key(|r| r.line);
        }
        let at = |row: u32| {
            let origin = &rows[row as usize].origin;
            (origin.file.to_string(), origin.line)
        };
        let clashes = matched
            .clashes()
            .iter()
            .map(|clash| StubClash {
                declaration: clash.declaration.clone(),
                calls: clash.calls,
                shipped: clash.shipped,
                rows: std::iter::once(clash.winner)
                    .chain(clash.losers.iter().copied())
                    .map(at)
                    .collect(),
            })
            .collect();
        StubReport { files, clashes }
    }

    /// How many files of the program are under a `node_modules/<package>/` folder, or under `node_modules/@types/<package>/` (`@types/scope__name` for
    /// `@scope/name`), where most packages' declarations are: names only, no text.
    fn files_of_package(&self, package: &str) -> u32 {
        let own = format!("/node_modules/{package}/");
        let types = format!(
            "/node_modules/@types/{}/",
            package.strip_prefix('@').map_or_else(
                || package.to_owned(),
                |scoped| scoped.replacen('/', "__", 1)
            )
        );
        let count = self
            .files()
            .filter(|file| {
                let name = file.node.file_name();
                name.contains(&own) || name.contains(&types)
            })
            .count();
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    fn match_stubs(&self, checker: &mut Checker, stubs: &Stubs) -> Matched {
        let rows = stubs.rows();
        // one resolution per module, whatever the number of rows that name it
        // (`None` is the bundled libraries: a global has no file)
        let mut modules: HashMap<&str, Result<Module, RowState>> = HashMap::new();
        let mut states = Vec::with_capacity(rows.len());
        // [shipped, user] row indexes per (declaration, calls)
        let mut claims: HashMap<(P<Node>, u32), [Vec<u32>; 2]> = HashMap::new();
        for (index, row) in rows.iter().enumerate() {
            let file = modules
                .entry(&row.target.module)
                .or_insert_with(|| self.module_named(checker, &row.target.module))
                .clone();
            let declarations = match file {
                Ok(file) => self.declarations_of(checker, file, row),
                Err(state) => Err(state),
            };
            match declarations {
                Err(state) => states.push(state),
                Ok(declarations) => {
                    let mut places: Vec<(String, u32)> = declarations
                        .iter()
                        .map(|&d| self.place_of_node(d))
                        .collect();
                    places.sort();
                    places.dedup();
                    states.push(RowState::Matched(places));
                    // a `[[type]]` row is matched and is never a call's row (S4 reads it by "is or extends")
                    if row.target.kind == TargetKind::Function {
                        let level = usize::from(row.origin.source == Source::User);
                        for declaration in declarations {
                            claims.entry((declaration, row.target.calls)).or_default()[level]
                                .push(index as u32);
                        }
                    }
                }
            }
        }

        let mut by_declaration = HashMap::new();
        let mut clashes = Vec::new();
        // The claims map is walked in no order: each entry is decided on its own, and the clashes are sorted below (rule 9).
        for ((declaration, calls), levels) in claims {
            let mut winner = Winner::default();
            for (level, mut candidates) in levels.into_iter().enumerate() {
                candidates.sort_by_key(|&r| {
                    let origin = &rows[r as usize].origin;
                    (origin.file.clone(), origin.line, r)
                });
                candidates.dedup();
                let Some((&first, rest)) = candidates.split_first() else {
                    continue;
                };
                if level == 1 {
                    winner.user = Some(first);
                } else {
                    winner.shipped = Some(first);
                }
                if !rest.is_empty() {
                    clashes.push(Clash {
                        declaration: self.place_of_node(declaration),
                        calls,
                        shipped: level == 0,
                        winner: first,
                        losers: rest.to_vec(),
                    });
                }
            }
            by_declaration.insert((declaration, calls), winner);
        }
        clashes.sort_by(|a, b| {
            (&a.declaration, a.calls, a.shipped, a.winner).cmp(&(
                &b.declaration,
                b.calls,
                b.shipped,
                b.winner,
            ))
        });
        Matched {
            by_declaration,
            states,
            clashes,
        }
    }

    /// The source file `module` names, as an import written in the program's entry file would resolve it (the program's own options): idle, saying why, when
    /// it names no file or a file this program did not load (nothing is loaded to find it).
    /// What a row's `module` names: the bundled libraries, an ambient module (`declare module "fs" { … }`, which the checker prefers to a file of the same name),
    /// or the file `find_module` resolves it to.
    pub(super) fn module_named(
        &self,
        checker: &mut Checker,
        module: &str,
    ) -> Result<Module, RowState> {
        if module == BUNDLED {
            return Ok(Module::Bundled);
        }
        if let Some(ambient) = checker.try_find_ambient_module_exported(module) {
            return Ok(Module::Ambient(ambient));
        }
        self.find_module(module).map(Module::File)
    }

    pub(super) fn find_module(&self, module: &str) -> Result<P<SourceFile>, RowState> {
        let host = ProgramHost(&**self.program.host());
        let resolver = tsrs_module::new_resolver(ResolverOptions {
            host: &host,
            compiler_options: self.program.options(),
            typings_location: String::new(),
            project_name: String::new(),
            extra_extensions: Vec::new(),
            package_json_cache: None,
        });
        // Resolution walks up from the containing file, never down: the root can be above the program's `node_modules`, so it starts from the entry
        // file, in the mode the program gives that file (ESM when the file is not held, which `open` rules out).
        let mode = self
            .program
            .get_source_file(&self.entry)
            .map_or(RESOLUTION_MODE_ESM, |file| {
                self.program.get_default_resolution_mode_for_file(file)
            });
        match resolver.resolve_module_name(module, &self.entry, mode, None) {
            Ok((resolved, _)) if resolved.is_resolved() => {
                let name = resolved.resolved_file_name;
                self.program.get_source_file(name).ok_or_else(|| {
                    RowState::Idle(format!(
                        "the module \"{module}\" is the file {}, which this program does not hold",
                        relative_to(&self.root, name)
                    ))
                })
            }
            _ => Err(RowState::Idle(format!(
                "the module \"{module}\" resolves to no file"
            ))),
        }
    }

    /// Every declaration the row's name finds in `file` (`None`: among the globals of the bundled libraries): the first part as an export of the module
    /// or as a global, each further part as a member of what was found.
    pub(super) fn declarations_of(
        &self,
        checker: &mut Checker,
        from: Module,
        row: &Row,
    ) -> Result<Vec<P<Node>>, RowState> {
        let module = &row.target.module;
        let first = &*row.target.name[0];
        let module_symbol = match from {
            Module::Bundled => None,
            Module::Ambient(symbol) => Some(symbol),
            Module::File(file) => Some(file.symbol().ok_or_else(|| {
                RowState::Idle(format!(
                    "the module \"{module}\" is a file that is not a module"
                ))
            })?),
        };
        let mut current: Vec<P<Symbol>> = if let Some(module_symbol) = module_symbol {
            let exports = exports_of_module(checker, module_symbol);
            let found: Vec<P<Symbol>> = exports.into_iter().filter(|s| s.name() == first).collect();
            if found.is_empty() {
                return Err(RowState::Broken(format!(
                    "the module \"{module}\" has no export \"{first}\""
                )));
            }
            found
        } else {
            // `Option::into_iter` is an iterator of zero or one item: `collect` makes it a `Vec`
            let global = checker.get_global_symbol_exported(first, SymbolFlags::All, None);
            if global.is_none() {
                return Err(RowState::Broken(format!("no global {first}")));
            }
            global.into_iter().collect()
        };
        for window in row.target.name.windows(2) {
            let (owner, member) = (&*window[0], &*window[1]);
            let mut next = Vec::new();
            for symbol in current {
                let symbol = resolve_alias(checker, symbol);
                let symbol = checker.get_merged_symbol_exported(symbol);
                // a namespace keeps its members in `exports`, an interface or a class in `members`
                for table in [symbol.exports(), symbol.members()].into_iter().flatten() {
                    if let Some(found) = table.lookup(member) {
                        next.push(resolve_alias(checker, found));
                    }
                }
                // a value (`declare var console: Console`) has the properties of its declared type: the declaration a call on it reaches
                if symbol
                    .flags()
                    .intersects(SymbolFlags::Variable | SymbolFlags::Property)
                {
                    let declared = checker.get_type_of_symbol_exported(symbol);
                    if let Some(found) = checker.get_property_of_type_exported(declared, member) {
                        next.push(resolve_alias(checker, found));
                    }
                }
            }
            if next.is_empty() {
                return Err(RowState::Broken(format!(
                    "\"{owner}\" has no member \"{member}\""
                )));
            }
            current = next;
        }
        let mut seen = HashSet::new();
        let mut declarations = Vec::new();
        for symbol in current {
            // a name the module only re-exports (`export { f } from "./impl"`) is an alias: the declarations are the ones it stands for
            let symbol = resolve_alias(checker, symbol);
            let symbol = checker.get_merged_symbol_exported(symbol);
            for &declaration in symbol.declarations() {
                if seen.insert(declaration) {
                    declarations.push(declaration);
                }
            }
        }
        if declarations.is_empty() {
            let last = &*row.target.name[row.target.name.len() - 1];
            return Err(RowState::Broken(format!("\"{last}\" has no declaration")));
        }
        Ok(declarations)
    }

    /// The written row that describes the call at `site` (a call, a JSX element or a tagged template): it is found by the **name** that is called, not
    /// by the resolved signature (06 §3). No cache: nothing in a request asks yet (W2 puts one beside the site's targets).
    ///
    /// Several declarations of the base with different rows: the user's level first, then the row that is first by its own (file, line).
    ///
    /// When no row is written, a **call expression** (never a JSX element, a tagged template or a `new`: their first argument is not the function the
    /// classes speak of) is read for a class from the declared signature of what it resolved to. Class 3 keeps the reason it had; `NoDeclaration` never
    /// gets a class. A written row wins even when it has no sentence (`flow = []` switches the derived row off).
    pub(crate) fn row_at(&self, checker: &mut Checker, site: P<Node>) -> Result<RowRef, NoRow> {
        match self.written_row_at(checker, site) {
            // 🦀 `why @ (A | B | C)` matches one of the three and also keeps the whole value under the name `why`
            Err(why @ (NoRow::NotDescribed | NoRow::ProjectName | NoRow::NotAName))
                if site.kind() == Kind::CallExpression =>
            {
                derived_class(checker, site).map(RowRef::Derived).ok_or(why)
            }
            other => other,
        }
    }

    /// Whether a row says that the value a call returns **is** the function it was given, or calls it with the arguments it was given (07 §2.3): the derived
    /// classes 1 and 2, and a written row that has `arg0 -> return` in `flow` or `return wraps arg0` in `wraps`. A written row with neither (`flow = []`
    /// included) says no, and wins over the class the types would give.
    pub(super) fn says_it_is_the_function(&self, row: RowRef) -> bool {
        match row {
            RowRef::Derived(_) => true,
            RowRef::Written(index) => {
                let row = &self.stubs.rows()[index as usize];
                // 🦀 `Derived::sentence` builds the sentence from the model's types, so the comparison reads no text. `Sentence` is not `Copy`, so the row's
                // own sentence is cloned into one to be compared.
                row.flow
                    .iter()
                    .any(|flow| Derived::Identity.sentence() == Sentence::Flow(flow.clone()))
                    || row.wraps.iter().any(|wraps| {
                        Derived::SameParameters.sentence() == Sentence::Wraps(wraps.clone())
                    })
            }
        }
    }

    fn written_row_at(&self, checker: &mut Checker, site: P<Node>) -> Result<RowRef, NoRow> {
        let (declarations, calls) = self.library_base(checker, site)?;
        let matched = self.matched(checker);
        let rows = self.stubs.rows();
        // the first row of each level by the row's own (file, line): no file text is read here. Overloads share one winner, so the usual case is
        // the same row each time round.
        // 🦀 `Origin` derives `Ord` (source, then file, then line), and within one level the source is the same, so `min_by_key` on it is that order.
        let first = |level: fn(Winner) -> Option<u32>| {
            declarations
                .iter()
                .filter_map(|&declaration| matched.winner(declaration, calls).and_then(level))
                .min_by_key(|&row| &rows[row as usize].origin)
        };
        first(|winner| winner.user)
            .or_else(|| first(|winner| winner.shipped))
            .map(RowRef::Written)
            .ok_or(NoRow::NotDescribed)
    }

    /// What a site calls, before any row is looked up: the declarations of the base of the call (all in libraries) and the number of `()` written after
    /// its name. The reasons it can have none are `NoRow`'s: not a site, a `new`, not a name, no declaration, or a declaration in project code. `row_at` and
    /// `stubs missing` both start here, so the two agree on what a library call is.
    pub(super) fn library_base(
        &self,
        checker: &mut Checker,
        site: P<Node>,
    ) -> Result<(Vec<P<Node>>, u32), NoRow> {
        let (location, calls) = base_of(site)?;
        let symbol = symbol_of_callee(checker, location).ok_or(NoRow::NotAName)?;
        let symbol = checker.get_merged_symbol_exported(symbol);
        let declarations = symbol.declarations();
        if declarations.is_empty() {
            return Err(NoRow::NoDeclaration);
        }
        let in_project = declarations.iter().any(|&declaration| {
            ast::get_source_file_of_node(declaration).is_some_and(|node| {
                self.is_project_code(File {
                    node,
                    _sem: PhantomData,
                    _one_thread: PhantomData,
                })
            })
        });
        if in_project {
            return Err(NoRow::ProjectName);
        }
        Ok((declarations.to_vec(), calls))
    }

    /// A declaration's file (relative to the root, or as the engine spells it) and its 1-based line.
    pub(super) fn place_of_node(&self, declaration: P<Node>) -> (String, u32) {
        let Some(file) = ast::get_source_file_of_node(declaration) else {
            return ("?".into(), 0);
        };
        let text = file.text();
        let pos = declaration.pos().source_offset().unwrap_or(0);
        let start = (tsrs_scanner::skip_trivia(text, pos) as usize).min(text.len());
        let line = 1 + text.as_bytes()[..start]
            .iter()
            .filter(|&&b| b == b'\n')
            .count();
        (
            relative_to(&self.root, file.file_name()),
            u32::try_from(line).unwrap_or(u32::MAX),
        )
    }
}

/// The class of a call that no row describes (spike A's rule, `engine/14-wrapped.md`), read from the signature the call resolved to: that signature is
/// instantiated by the call's types, but its `declaration()` is the declaration's node, and the declaration's own signature still names its type parameters.
/// `None` is class 3: no declaration, no parameter, or anything that is neither of the two.
pub(super) fn derived_class(checker: &mut Checker, call: P<Node>) -> Option<Derived> {
    let declaration = checker
        .get_resolved_signature_exported(call)
        .declaration()?;
    let signature = checker.get_signature_from_declaration_exported(declaration);
    // `parameters()` leaves out a `this` parameter
    let first = *signature.parameters().first()?;
    let parameter = checker.get_type_of_symbol_exported(first);
    let returned = checker.get_return_type_of_signature_exported(signature);
    if parameter.flags().intersects(TypeFlags::TypeParameter) && parameter == returned {
        return Some(Derived::Identity);
    }
    // 🦀 a slice pattern: `[one]` matches a slice of exactly one element and binds it
    let [inner] = checker.get_signatures_of_type_exported(parameter, SignatureKind::Call)[..]
    else {
        return None;
    };
    let [outer] = checker.get_signatures_of_type_exported(returned, SignatureKind::Call)[..] else {
        return None;
    };
    let (inner, outer) = (inner.parameters(), outer.parameters());
    // a rest parameter of a type parameter compares as that parameter: the types are the same type, one for one
    let same = !inner.is_empty()
        && inner.len() == outer.len()
        && inner.iter().zip(outer.iter()).all(|(&a, &b)| {
            checker.get_type_of_symbol_exported(a) == checker.get_type_of_symbol_exported(b)
        });
    same.then_some(Derived::SameParameters)
}

/// The base of a site: the node whose symbol names the callee, and how many calls written in place lie between it and the site.
fn base_of(site: P<Node>) -> Result<(P<Node>, u32), NoRow> {
    let callee = match site.kind() {
        Kind::CallExpression => CallOrNew::cast(site).and_then(CallOrNew::callee),
        Kind::NewExpression => return Err(NoRow::Construct),
        Kind::TaggedTemplateExpression => TaggedTemplate::cast(site).map(TaggedTemplate::tag),
        Kind::JsxOpeningElement | Kind::JsxSelfClosingElement => tag_name_of(site),
        _ => return Err(NoRow::NotASite),
    };
    let mut node = callee.ok_or(NoRow::NotAName)?;
    let mut calls = 0;
    // 🦀 `loop` runs until a `break`, `return` or `?`; each lap peels the parentheses, `!`, `as` and `satisfies` off the node, then one call if there is one
    loop {
        node = unwrap_expression(node);
        match CallOrNew::cast(node) {
            Some(call) if node.kind() == Kind::CallExpression => {
                node = call.callee().ok_or(NoRow::NotAName)?;
                calls += 1;
            }
            _ => break,
        }
    }
    // the checker names the property of `a["id"]` at the literal, not at the access
    if node.kind() == Kind::ElementAccessExpression {
        let key = ElementAccess::cast(node)
            .map(ElementAccess::argument)
            .filter(|key| ast::is_string_literal_like(*key))
            .ok_or(NoRow::NotAName)?;
        return Ok((key, calls));
    }
    Ok((node, calls))
}

/// What a module exports by name: its exports, or, for `export = X`, the exports of `X`. The one reading of a module's names, for `declarations_of` and for
/// `stubs missing`.
pub(super) fn exports_of_module(checker: &mut Checker, module_symbol: P<Symbol>) -> Vec<P<Symbol>> {
    let exports = checker.get_exports_of_module_exported(module_symbol);
    // `export = X`: the module's exports are X's
    if let Some(equals) = exports.iter().find(|s| s.name() == "export=").copied() {
        let target = resolve_alias(checker, equals);
        return checker.get_exports_of_module_exported(target);
    }
    exports
}

pub(super) fn resolve_alias(checker: &mut Checker, symbol: P<Symbol>) -> P<Symbol> {
    if symbol.flags().intersects(SymbolFlags::Alias) {
        checker.get_aliased_symbol(symbol)
    } else {
        symbol
    }
}

#[cfg(test)]
mod tests {
    use super::super::project::to_engine_path;
    use super::*;
    use std::path::{Path, PathBuf};

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stubs/match")
    }

    /// The program of the `match` fixture, with `stubs` as its rows: a program's table is built from one set of stubs, so a test that asks about other rows opens
    /// a program of its own.
    fn open_with(stubs: &Stubs) -> Sem {
        Sem::open(&fixture(), Path::new("src/main.ts"))
            .unwrap()
            .with_stubs(stubs.clone())
    }

    fn user_rows() -> Stubs {
        let text = std::fs::read_to_string(fixture().join("stubs/rows.toml")).unwrap();
        let (stubs, problems) = Stubs::none().with(&[("stubs/rows.toml", &text)]);
        assert!(problems.is_empty(), "{problems:?}");
        stubs
    }

    /// The state of the row spelled `module name` (`name` as written, `()` included) of the user's rows.
    fn state_of(sem: &Sem, stubs: &Stubs, module: &str, name: &str) -> RowState {
        let mut checker = sem.checker().unwrap();
        let matched = sem.matched(&mut checker);
        let index = stubs
            .rows()
            .iter()
            .position(|r| {
                let mut written = r.target.name.join(".");
                written.push_str(&"()".repeat(r.target.calls as usize));
                &*r.target.module == module && written == name
            })
            .unwrap_or_else(|| panic!("no row `{module} {name}`"));
        matched.states()[index].clone()
    }

    fn places(state: &RowState) -> &[(String, u32)] {
        match state {
            RowState::Matched(places) => places,
            other => panic!("not matched: {other:?}"),
        }
    }

    #[test]
    fn a_deep_module_and_the_main_file_find_the_same_declaration() {
        let stubs = user_rows();
        let sem = open_with(&stubs);
        let deep = state_of(&sem, &stubs, "lib/Tools", "id");
        let main = state_of(&sem, &stubs, "lib", "Tools.id");
        assert_eq!(
            places(&deep),
            [("node_modules/lib/Tools.d.ts".to_string(), 1)]
        );
        assert_eq!(deep, main);
    }

    #[test]
    fn a_module_only_re_exported_is_found_through_the_resolver() {
        let stubs = user_rows();
        let sem = open_with(&stubs);
        let hidden = state_of(&sem, &stubs, "lib/Hidden", "hid");
        assert_eq!(
            places(&hidden),
            [("node_modules/lib/Hidden.d.ts".to_string(), 1)]
        );
    }

    #[test]
    fn a_module_on_disk_that_nothing_imports_is_idle() {
        let stubs = user_rows();
        let sem = open_with(&stubs);
        match state_of(&sem, &stubs, "lib/Unused", "x") {
            RowState::Idle(why) => assert!(why.contains("does not hold"), "{why}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_module_that_resolves_to_nothing_is_idle_with_that_reason() {
        let stubs = user_rows();
        let sem = open_with(&stubs);
        assert_eq!(
            state_of(&sem, &stubs, "nowhere/at-all", "f"),
            RowState::Idle("the module \"nowhere/at-all\" resolves to no file".into())
        );
    }

    #[test]
    fn a_missing_name_is_broken_and_says_which() {
        let stubs = user_rows();
        let sem = open_with(&stubs);
        assert_eq!(
            state_of(&sem, &stubs, "lib/Tools", "nope"),
            RowState::Broken("the module \"lib/Tools\" has no export \"nope\"".into())
        );
        // a missing member says the owner and the member (a table is built from one set of stubs, so another program for these)
        let (stubs, problems) = Stubs::none().with(&[(
            "m.toml",
            "format = 1\npackage = \"p\"\n\n[[function]]\nmodule = \"lib\"\nname = \"Svc.nope\"\nflow = [\"arg0 -> return\"]\n",
        )]);
        assert!(problems.is_empty());
        let sem = open_with(&stubs);
        assert_eq!(
            state_of(&sem, &stubs, "lib", "Svc.nope"),
            RowState::Broken("\"Svc\" has no member \"nope\"".into())
        );
    }

    #[test]
    fn overloads_give_every_declaration() {
        let stubs = user_rows();
        let sem = open_with(&stubs);
        let over = state_of(&sem, &stubs, "lib/Tools", "over");
        let lines: Vec<u32> = places(&over).iter().map(|p| p.1).collect();
        assert_eq!(lines, [6, 7, 8]);
    }

    #[test]
    fn a_member_of_an_interface_and_of_a_class_are_found() {
        let stubs = user_rows();
        let sem = open_with(&stubs);
        assert_eq!(
            places(&state_of(&sem, &stubs, "lib", "Svc.of")),
            [("node_modules/lib/index.d.ts".to_string(), 6)]
        );
        assert_eq!(
            places(&state_of(&sem, &stubs, "lib", "Box.put")),
            [("node_modules/lib/index.d.ts".to_string(), 8)]
        );
    }

    #[test]
    fn export_equals_a_namespace_matches_its_members_and_not_the_namespace_name() {
        let stubs = user_rows();
        let sem = open_with(&stubs);
        assert_eq!(
            places(&state_of(&sem, &stubs, "react", "useCallback")),
            [("node_modules/@types/react/index.d.ts".to_string(), 4)]
        );
        assert_eq!(
            state_of(&sem, &stubs, "react", "React.useCallback"),
            RowState::Broken("the module \"react\" has no export \"React\"".into())
        );
    }

    #[test]
    fn a_type_row_is_matched_and_is_not_in_the_map() {
        let stubs = user_rows();
        let sem = open_with(&stubs);
        let key = state_of(&sem, &stubs, "lib", "Key");
        assert_eq!(
            places(&key),
            [("node_modules/lib/index.d.ts".to_string(), 9)]
        );
        let mut checker = sem.checker().unwrap();
        let matched = sem.matched(&mut checker);
        // every declaration in the map belongs to a function row
        for winner in matched.by_declaration.values() {
            let row = &stubs.rows()[winner.row().unwrap() as usize];
            assert_eq!(row.target.kind, TargetKind::Function);
        }
    }

    #[test]
    fn a_count_of_calls_goes_in_the_key_and_not_in_the_match() {
        let stubs = user_rows();
        let sem = open_with(&stubs);
        let keep = state_of(&sem, &stubs, "lib/Tools", "keep()");
        assert_eq!(
            places(&keep),
            [("node_modules/lib/Tools.d.ts".to_string(), 2)]
        );
        let mut checker = sem.checker().unwrap();
        let matched = sem.matched(&mut checker);
        let calls: Vec<u32> = matched.by_declaration.keys().map(|k| k.1).collect();
        assert!(calls.contains(&1) && calls.contains(&0));
    }

    #[test]
    fn two_spellings_of_one_declaration_are_one_clash_and_the_first_line_wins() {
        let stubs = user_rows();
        let sem = open_with(&stubs);
        let mut checker = sem.checker().unwrap();
        let matched = sem.matched(&mut checker);
        assert_eq!(matched.clashes().len(), 1, "{:?}", matched.clashes());
        let clash = &matched.clashes()[0];
        assert_eq!(
            clash.declaration,
            ("node_modules/lib/Tools.d.ts".to_string(), 1)
        );
        assert!(!clash.shipped);
        let rows = stubs.rows();
        let (winner, loser) = (
            &rows[clash.winner as usize],
            &rows[clash.losers[0] as usize],
        );
        // the row order is by target (`lib` before `lib/Tools`), not by line: the line decides
        assert_eq!(clash.losers.len(), 1);
        assert_eq!(
            (&*winner.target.module, winner.origin.line),
            ("lib/Tools", 5)
        );
        assert_eq!((&*loser.target.module, loser.origin.line), ("lib", 10));
        let declaration = matched
            .by_declaration
            .iter()
            .find(|(k, _)| k.1 == 0 && matched.winner(k.0, 0).unwrap().user == Some(clash.winner))
            .map(|(k, _)| k.0)
            .unwrap();
        assert_eq!(
            matched.winner(declaration, 0).unwrap().row(),
            Some(clash.winner)
        );
    }

    #[test]
    fn a_user_row_beats_the_shipped_row_on_one_declaration() {
        let text = std::fs::read_to_string(fixture().join("stubs/user-react.toml")).unwrap();
        let (stubs, problems) = Stubs::shipped().with(&[("stubs/user-react.toml", &text)]);
        assert!(problems.is_empty());
        let sem = open_with(&stubs);
        let mut checker = sem.checker().unwrap();
        let matched = sem.matched(&mut checker);
        let rows = stubs.rows();
        let winners: Vec<(String, Winner)> = matched
            .by_declaration
            .values()
            .map(|w| (rows[w.row().unwrap() as usize].target.name.join("."), *w))
            .collect();
        let memo = winners.iter().find(|(n, _)| n == "memo").unwrap().1;
        let (user, shipped) = (memo.user.unwrap(), memo.shipped.unwrap());
        assert_eq!(rows[user as usize].origin.source, Source::User);
        assert_eq!(rows[shipped as usize].origin.source, Source::Shipped);
        assert_eq!(memo.row(), memo.user, "the user's row is the answer");
        // `forwardRef` has only the shipped row
        let forward = winners.iter().find(|(n, _)| n == "forwardRef").unwrap().1;
        assert_eq!((forward.user, forward.shipped.is_some()), (None, true));
        assert!(matched.clashes().is_empty(), "one row a level is no clash");
    }

    #[test]
    fn the_shipped_rows_do_not_clash_with_each_other() {
        let stubs = Stubs::shipped();
        let sem = open_with(&stubs);
        let mut checker = sem.checker().unwrap();
        let matched = sem.matched(&mut checker);
        assert!(matched.clashes().is_empty(), "{:?}", matched.clashes());
        assert!(
            matched
                .states()
                .iter()
                .all(|s| matches!(s, RowState::Matched(_)))
        );
    }

    #[test]
    fn the_table_is_built_once_and_a_second_call_returns_it() {
        let stubs = user_rows();
        let sem = open_with(&stubs);
        let before = MATCHES.with(std::cell::Cell::get);
        let mut checker = sem.checker().unwrap();
        let first: *const Matched = sem.matched(&mut checker);
        let second: *const Matched = sem.matched(&mut checker);
        assert!(std::ptr::eq(first, second));
        assert_eq!(MATCHES.with(std::cell::Cell::get), before + 1);
    }

    #[test]
    fn a_clash_says_whether_its_rows_are_shipped() {
        let text = "format = 1\npackage = \"match\"\n\n[[function]]\nmodule = \"lib/Tools\"\nname = \"id\"\nflow = [\"arg0 -> return\"]\n\n[[function]]\nmodule = \"lib\"\nname = \"Tools.id\"\nflow = [\"arg0 -> return\"]\n";
        let shipped = Stubs::none().with_shipped_text(&[("s.toml", text)]);
        let report = open_with(&shipped).stub_report();
        assert_eq!(report.clashes.len(), 1);
        assert!(report.clashes[0].shipped);
        let (user, problems) = Stubs::none().with(&[("u.toml", text)]);
        assert!(problems.is_empty());
        let report = open_with(&user).stub_report();
        assert_eq!(report.clashes.len(), 1);
        assert!(!report.clashes[0].shipped);
    }

    #[test]
    fn the_report_is_built_from_the_table_once_and_twice_is_equal() {
        let stubs = user_rows();
        let sem = open_with(&stubs);
        let before = MATCHES.with(std::cell::Cell::get);
        let first = sem.stub_report();
        let second = sem.stub_report();
        assert_eq!(first, second);
        assert_eq!(MATCHES.with(std::cell::Cell::get), before + 1);
    }

    #[test]
    fn a_package_below_the_root_is_found_from_the_program_entry_file() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stubs/match-nested");
        let text = std::fs::read_to_string(root.join("rows.toml")).unwrap();
        let (stubs, problems) = Stubs::none().with(&[("rows.toml", &text)]);
        assert!(problems.is_empty(), "{problems:?}");
        let sem = Sem::open(&root, Path::new("app/src/main.ts"))
            .unwrap()
            .with_stubs(stubs.clone());
        assert_eq!(
            places(&state_of(&sem, &stubs, "lib", "nested")),
            [("app/node_modules/lib/index.d.ts".to_string(), 1)]
        );
    }

    fn bundled_rows() -> Stubs {
        let text = std::fs::read_to_string(fixture().join("stubs/bundled.toml")).unwrap();
        let (stubs, problems) = Stubs::none().with(&[("stubs/bundled.toml", &text)]);
        assert!(problems.is_empty(), "{problems:?}");
        stubs
    }

    /// Every `a.b` access in `src/main.ts` that reads `written`, in source order: the name node of each.
    fn accesses_named(sem: &Sem, written: &str) -> Vec<P<Node>> {
        fn walk(node: P<Node>, text: &str, written: &str, found: &mut Vec<P<Node>>) {
            if node.kind() == ast::Kind::PropertyAccessExpression {
                let start = tsrs_scanner::skip_trivia(text, node.pos().source_offset().unwrap());
                let end = node.end().source_offset().unwrap();
                if text[start as usize..end as usize] == *written {
                    found.extend(node.name());
                }
            }
            node.for_each_child(&mut |child| {
                walk(child, text, written, found);
                false
            });
        }
        let file = sem
            .program
            .get_source_file(&to_engine_path(
                &fixture().join("src/main.ts").canonicalize().unwrap(),
            ))
            .unwrap();
        let mut found = Vec::new();
        walk(file.as_node(), file.text(), written, &mut found);
        found
    }

    /// The agreement step 3 relies on: the symbol the checker gives the call's callee has a declaration in the row's set.
    fn callee_is_in_row(sem: &Sem, stubs: &Stubs, module: &str, row: &str, written: &str) {
        let places_of_row = places(&state_of(sem, stubs, module, row)).to_vec();
        let names = accesses_named(sem, written);
        assert!(!names.is_empty(), "no `{written}` in main.ts");
        let mut checker = sem.checker().unwrap();
        for name in names {
            let symbol = checker.get_symbol_at_location_exported(name).unwrap();
            let symbol = resolve_alias(&mut checker, symbol);
            let symbol = checker.get_merged_symbol_exported(symbol);
            let reached: Vec<(String, u32)> = symbol
                .declarations()
                .iter()
                .map(|&d| sem.place_of_node(d))
                .collect();
            assert!(
                reached.iter().any(|r| places_of_row.contains(r)),
                "`{written}` reaches {reached:?}, the row {row} has {places_of_row:?}"
            );
        }
    }

    #[test]
    fn the_bundled_libraries_match_a_global_and_members_through_the_declared_type() {
        let stubs = bundled_rows();
        let sem = open_with(&stubs);
        let name = |s: &str| state_of(&sem, &stubs, "typescript:lib", s);
        // spike 2: the overloads of `stringify`
        assert_eq!(places(&name("JSON.stringify")).len(), 2);
        for row in ["console.log", "Promise.resolve", "Promise.then"] {
            let state = name(row);
            assert!(!places(&state).is_empty(), "{row}");
        }
        assert_eq!(name("nope"), RowState::Broken("no global nope".into()));
        assert_eq!(
            places(&state_of(&sem, &stubs, "lib", "toolbox.run")),
            [("node_modules/lib/index.d.ts".to_string(), 20)]
        );
    }

    #[test]
    fn a_row_finds_the_declaration_the_call_reaches() {
        let stubs = bundled_rows();
        let sem = open_with(&stubs);
        for (module, row, written) in [
            ("typescript:lib", "JSON.stringify", "JSON.stringify"),
            ("typescript:lib", "console.log", "console.log"),
            ("typescript:lib", "Promise.resolve", "Promise.resolve"),
            ("typescript:lib", "Promise.then", "Promise.resolve(1).then"),
            ("lib", "toolbox.run", "toolbox.run"),
        ] {
            callee_is_in_row(&sem, &stubs, module, row, written);
        }
    }

    // ---- `row_at` (step 3)

    /// `hidden` is declared in a file the package's `exports` hides and the package's main module only re-exports: a row on `pkg: hidden` is about the declaration
    /// the re-exported name stands for, so a call of it in project code finds that row (the alias is resolved by `declarations_of`).
    #[test]
    fn a_row_on_a_re_exported_name_describes_calls_of_the_function() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stubs/missing");
        let stubs = rows_from(&format!(
            "format = 1\npackage = \"pkg\"\n\n{}",
            function_row("pkg", "hidden")
        ));
        let sem = Sem::open(&root, Path::new("src/main.ts"))
            .unwrap()
            .with_stubs(stubs.clone());
        let call = site_in(&sem, &root.join("src/main.ts"), "hidden(() => {})");
        let mut checker = sem.checker().unwrap();
        assert!(matches!(
            sem.row_at(&mut checker, call),
            Ok(RowRef::Written(_))
        ));
    }

    /// The one site (call, JSX element, tagged template, `new`) in `src/sites.tsx` whose source text is exactly `written`.
    fn site(sem: &Sem, written: &str) -> P<Node> {
        site_in(sem, &fixture().join("src/sites.tsx"), written)
    }

    fn site_in(sem: &Sem, path: &Path, written: &str) -> P<Node> {
        fn walk(node: P<Node>, text: &str, written: &str, found: &mut Vec<P<Node>>) {
            if matches!(
                node.kind(),
                ast::Kind::CallExpression
                    | ast::Kind::NewExpression
                    | ast::Kind::TaggedTemplateExpression
                    | ast::Kind::JsxSelfClosingElement
                    | ast::Kind::JsxOpeningElement
            ) {
                let start = tsrs_scanner::skip_trivia(text, node.pos().source_offset().unwrap());
                let end = node.end().source_offset().unwrap();
                if text[start as usize..end as usize] == *written {
                    found.push(node);
                }
            }
            node.for_each_child(&mut |child| {
                walk(child, text, written, found);
                false
            });
        }
        let file = sem
            .program
            .get_source_file(&to_engine_path(&path.canonicalize().unwrap()))
            .unwrap();
        let mut found = Vec::new();
        walk(file.as_node(), file.text(), written, &mut found);
        assert_eq!(found.len(), 1, "`{written}`: {} sites", found.len());
        found[0]
    }

    /// `row_at` for the site written `written`, on a program of its own: a program's table is built from one set of stubs.
    fn row_in(stubs: &Stubs, written: &str) -> Result<RowRef, NoRow> {
        let sem = open_with(stubs);
        let mut checker = sem.checker().unwrap();
        sem.row_at(&mut checker, site(&sem, written))
    }

    /// The same, without the class: only what a row says (`written_row_at`).
    fn written_in(stubs: &Stubs, written: &str) -> Result<RowRef, NoRow> {
        let sem = open_with(stubs);
        let mut checker = sem.checker().unwrap();
        sem.written_row_at(&mut checker, site(&sem, written))
    }

    /// A row as its file spells it: `module name`, `()` included.
    fn spelled(stubs: &Stubs, row: Result<RowRef, NoRow>) -> String {
        let RowRef::Written(index) = row.unwrap() else {
            panic!("a class, not a written row")
        };
        let row = &stubs.rows()[index as usize];
        let mut name = row.target.name.join(".");
        name.push_str(&"()".repeat(row.target.calls as usize));
        format!("{} {name}", row.target.module)
    }

    fn rows_from(text: &str) -> Stubs {
        let (stubs, problems) = Stubs::none().with(&[("t.toml", text)]);
        assert!(problems.is_empty(), "{problems:?}");
        stubs
    }

    fn function_row(module: &str, name: &str) -> String {
        format!(
            "[[function]]\nmodule = \"{module}\"\nname = \"{name}\"\nflow = [\"arg0 -> return\"]\n\n"
        )
    }

    fn rows_of_functions(names: &[(&str, &str)]) -> Stubs {
        let mut text = String::from("format = 1\npackage = \"t\"\n\n");
        for (module, name) in names {
            text.push_str(&function_row(module, name));
        }
        rows_from(&text)
    }

    #[test]
    fn one_function_imported_five_ways_has_one_row_at_every_site() {
        let stubs = user_rows();
        let answers: Vec<String> = ["L.id(f)", "id(f)", "same(f)", "ns.id(f)", "direct(f)"]
            .iter()
            .map(|written| spelled(&stubs, row_in(&stubs, written)))
            .collect();
        // the rows file names the declaration twice (`lib/Tools id` first, `lib Tools.id`): the first by line wins, at every site
        assert_eq!(answers, ["lib/Tools id"; 5]);
    }

    #[test]
    fn a_curried_call_is_found_by_the_number_of_calls_written() {
        let both = rows_of_functions(&[("lib/Tools", "keep"), ("lib/Tools", "keep()")]);
        let outer = r#"keep("x")((n: string) => {})"#;
        assert_eq!(spelled(&both, row_in(&both, outer)), "lib/Tools keep()");
        assert_eq!(
            spelled(&both, row_in(&both, r#"keep("x")"#)),
            "lib/Tools keep"
        );
        // the fixture's rows have `keep()` only: the inner call is not described
        let only = user_rows();
        assert_eq!(spelled(&only, row_in(&only, outer)), "lib/Tools keep()");
        assert_eq!(row_in(&only, r#"keep("x")"#), Err(NoRow::NotDescribed));
        // a first call kept in a name is the project's name
        assert_eq!(written_in(&both, "k(f)"), Err(NoRow::ProjectName));
        // its signature is `keep`'s inner function type: a function given, a function with its parameters returned (step 4)
        assert_eq!(
            row_in(&both, "k(f)"),
            Ok(RowRef::Derived(Derived::SameParameters))
        );
    }

    #[test]
    fn two_exports_declared_with_one_type_have_their_own_rows() {
        let both = rows_of_functions(&[("lib", "a"), ("lib", "b")]);
        assert_eq!(spelled(&both, row_in(&both, "a(1)")), "lib a");
        assert_eq!(spelled(&both, row_in(&both, "b(1)")), "lib b");
        let only_a = rows_of_functions(&[("lib", "a")]);
        assert_eq!(spelled(&only_a, row_in(&only_a, "a(1)")), "lib a");
        assert_eq!(row_in(&only_a, "b(1)"), Err(NoRow::NotDescribed));
    }

    #[test]
    fn the_user_row_is_the_answer_over_the_shipped_one() {
        let text = std::fs::read_to_string(fixture().join("stubs/user-react.toml")).unwrap();
        // the shipped `react.toml` describes `memo`, and so does the fixture's `user-react.toml`
        let both = Stubs::shipped().with(&[("stubs/user-react.toml", &text)]).0;
        let source_of = |stubs: &Stubs| {
            let RowRef::Written(index) = row_in(stubs, "memo(f)").unwrap() else {
                panic!("a class, not a written row")
            };
            stubs.rows()[index as usize].origin.source
        };
        assert_eq!(source_of(&both), Source::User);
        assert_eq!(source_of(&Stubs::shipped()), Source::Shipped);
    }

    #[test]
    fn an_element_access_with_a_literal_key_is_a_name_and_a_computed_one_is_not() {
        let stubs = user_rows();
        assert_eq!(
            spelled(&stubs, row_in(&stubs, r#"Tools["id"](f)"#)),
            "lib/Tools id"
        );
        assert_eq!(row_in(&stubs, "Tools[key](f)"), Err(NoRow::NotAName));
    }

    #[test]
    fn parentheses_a_bang_and_a_cast_around_the_callee_do_not_hide_the_name() {
        let stubs = user_rows();
        for written in [
            "(Tools.id)(f)",
            "Tools.id!(f)",
            "(Tools.id as typeof Tools.id)(f)",
        ] {
            assert_eq!(
                spelled(&stubs, row_in(&stubs, written)),
                "lib/Tools id",
                "{written}"
            );
        }
    }

    #[test]
    fn a_tagged_template_and_a_jsx_element_are_asked_by_their_tag() {
        let stubs = rows_of_functions(&[("lib/Tools", "tag"), ("lib/Tools", "Comp")]);
        assert_eq!(spelled(&stubs, row_in(&stubs, "tag`x`")), "lib/Tools tag");
        assert_eq!(
            spelled(&stubs, row_in(&stubs, "<Comp a={1} />")),
            "lib/Tools Comp"
        );
    }

    #[test]
    fn a_new_a_missing_package_and_a_project_function_have_no_row_and_say_why() {
        let stubs = user_rows();
        assert_eq!(row_in(&stubs, "new Box()"), Err(NoRow::Construct));
        assert_eq!(row_in(&stubs, "gone(1)"), Err(NoRow::NoDeclaration));
        assert_eq!(written_in(&stubs, "mine(1)"), Err(NoRow::ProjectName));
        // `<T>(x: T): T` is class 1 (step 4)
        assert_eq!(
            row_in(&stubs, "mine(1)"),
            Ok(RowRef::Derived(Derived::Identity))
        );
    }

    // ---- the derived classes (step 4)

    fn derived_fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stubs/derived")
    }

    /// `row_at` on a site of `derived/src/main.tsx`, with the given rows, on a program of its own.
    fn class_with(stubs: &Stubs, written: &str) -> Result<RowRef, NoRow> {
        let sem = Sem::open(&derived_fixture(), Path::new("src/main.tsx"))
            .unwrap()
            .with_stubs(stubs.clone());
        let mut checker = sem.checker().unwrap();
        let site = site_in(&sem, &derived_fixture().join("src/main.tsx"), written);
        sem.row_at(&mut checker, site)
    }

    fn class_of_site(written: &str) -> Result<RowRef, NoRow> {
        class_with(&Stubs::none(), written)
    }

    const ONE: Result<RowRef, NoRow> = Ok(RowRef::Derived(Derived::Identity));
    const TWO: Result<RowRef, NoRow> = Ok(RowRef::Derived(Derived::SameParameters));

    #[test]
    fn class_one_is_a_type_parameter_that_is_returned() {
        for written in ["memo(f)", "useCallback(f, [])", "over(g, true)", "mine(f)"] {
            assert_eq!(class_of_site(written), ONE, "{written}");
        }
    }

    #[test]
    fn the_overload_the_call_chose_is_the_one_read() {
        // `over(g)` chose the first overload, `() => void` against `() => void`: the parameter list is empty, so it is class 3
        assert_eq!(class_of_site("over(g)"), Err(NoRow::ProjectName));
    }

    #[test]
    fn class_two_is_a_function_given_and_a_function_with_its_parameters_returned() {
        for written in [
            "debounce((a: string, b: number) => { void a; void b; })",
            "typed((a) => a.length)",
            r#"wrapWith({ name: "c" })((a: string, n: number) => a.length + n)"#,
            r#"Effect.fn("x")(function* (a: string) { void a; return 1; })"#,
        ] {
            assert_eq!(class_of_site(written), TWO, "{written}");
        }
    }

    #[test]
    fn class_three_keeps_the_reason_it_had() {
        for written in [
            // the return type is not callable
            "Effect.gen(function* () { return 2; })",
            // both parameter lists are empty
            "watch(() => {})",
            "watchEffect(() => {})",
            // the lists differ
            "create((set, get) => { void set; return get(); })",
            "forwardRef((props: { n: number }, ref: HTMLElement) => { void ref; return props.n; })",
            "lazy(async () => ({ default: 1 }))",
            // `Function` has no call signature
            "plain(f)",
            // the first call of a curried wrapper, and of `Effect.fn`
            r#"wrapWith({ name: "c" })"#,
            r#"Effect.fn("x")"#,
        ] {
            // every base here is a name of the project, so the reason is `ProjectName`
            assert_eq!(class_of_site(written), Err(NoRow::ProjectName), "{written}");
        }
    }

    #[test]
    fn a_project_wrapper_is_class_one_with_project_name_underneath() {
        // no written row can name a project's function: the same call without a class says why
        let sem = Sem::open(&derived_fixture(), Path::new("src/main.tsx")).unwrap();
        let mut checker = sem.checker().unwrap();
        let site = site_in(&sem, &derived_fixture().join("src/main.tsx"), "mine(f)");
        assert_eq!(
            sem.written_row_at(&mut checker, site),
            Err(NoRow::ProjectName)
        );
        assert_eq!(class_of_site("mine(f)"), ONE);
    }

    #[test]
    fn a_jsx_element_a_tagged_template_and_a_new_get_no_class() {
        assert_eq!(class_of_site("<Holder a={1} />"), Err(NoRow::ProjectName));
        assert_eq!(class_of_site("tagged`x`"), Err(NoRow::ProjectName));
        assert_eq!(class_of_site("new Maker(g)"), Err(NoRow::Construct));
    }

    #[test]
    fn a_library_function_with_no_row_is_class_one_and_with_a_row_without_a_sentence_is_the_row() {
        // `memo` of `@types/react` is `<T>(component: T): T`
        assert_eq!(row_in(&Stubs::none(), "memo(f)"), ONE);
        // a written row wins over the class even when it says nothing: `flow = []` switches the derived row off
        let silent = rows_from(
            "format = 1\npackage = \"t\"\n\n[[function]]\nmodule = \"react\"\nname = \"memo\"\nflow = []\n",
        );
        assert_eq!(spelled(&silent, row_in(&silent, "memo(f)")), "react memo");
        // the unresolved import of a missing package has no declaration, so no class
        assert_eq!(row_in(&Stubs::none(), "gone(1)"), Err(NoRow::NoDeclaration));
    }

    #[test]
    fn the_sentences_of_a_class_are_the_two_fixed_ones() {
        use crate::stubs::{Flow, Wraps};
        let arg0 = Place {
            base: Base::Plain(Plain::Arg(0)),
            steps: vec![],
        };
        let ret = Place {
            base: Base::Plain(Plain::Return),
            steps: vec![],
        };
        assert_eq!(
            Derived::Identity.sentence(),
            Sentence::Flow(Flow {
                from: arg0.clone(),
                to: ret.clone()
            })
        );
        assert_eq!(
            Derived::SameParameters.sentence(),
            Sentence::Wraps(Wraps {
                outer: ret,
                inner: arg0
            })
        );
    }
}
