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

use std::collections::{HashMap, HashSet};

use tsrs_ast::{self as ast, Node, SourceFile, Symbol, SymbolFlags};
use tsrs_checker::Checker;
use tsrs_compiler::CompilerHost;
use tsrs_core::{P, RESOLUTION_MODE_ESM};
use tsrs_module::{ResolutionHost, ResolverOptions};
use tsrs_vfs::FS;

use super::Sem;
use super::project::relative_to;
use crate::stubs::{Row, Source, Stubs, TargetKind};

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

/// What the rows say about this program's libraries. Built once per loaded program, on first use (`Sem::matched`).
pub(crate) struct Matched {
    /// (declaration, number of `()`) → the winning rows. Only asked "is it in" (`winner`), never walked to make output (rule 9).
    by_declaration: HashMap<(P<Node>, u32), Winner>,
    /// One per row, in the order of `Stubs::rows()`. A `[[type]]` row has its state here and no entry above.
    states: Vec<RowState>,
    /// Sorted by (file, line, calls, level, winner).
    clashes: Vec<Clash>,
    /// The `Stubs` this was built from.
    digest: [u8; 16],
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
    /// The table of what `stubs` say about this program's libraries, built by the first call and kept for the life of the program. A later call with
    /// stubs of another digest is a bug of the caller (a `Project` always passes its own): a debug build stops, a release build answers the table it has.
    ///
    /// The checker is the caller's (one handle at a time, H1): this never asks for one.
    pub(crate) fn matched(&self, checker: &mut Checker, stubs: &Stubs) -> &Matched {
        // 🦀 `OnceCell` is a slot that is empty until the first `get_or_init`, which runs the closure and keeps its answer; every later call returns a
        // reference to that same answer, and the closure is not run again. Setting it needs only `&self`, which is why `Sem` can fill it from a `&self`
        // method, as `bodies` is filled behind a `RefCell`.
        let matched = self.matched.get_or_init(|| {
            #[cfg(test)]
            MATCHES.with(|n| n.set(n.get() + 1));
            self.match_stubs(checker, stubs)
        });
        debug_assert_eq!(
            matched.digest,
            stubs.digest(),
            "a program's table is built from one set of stubs"
        );
        matched
    }

    fn match_stubs(&self, checker: &mut Checker, stubs: &Stubs) -> Matched {
        let rows = stubs.rows();
        // one resolution per module, whatever the number of rows that name it
        // (`None` is the bundled libraries: a global has no file)
        let mut modules: HashMap<&str, Result<Option<P<SourceFile>>, RowState>> = HashMap::new();
        let mut states = Vec::with_capacity(rows.len());
        // [shipped, user] row indexes per (declaration, calls)
        let mut claims: HashMap<(P<Node>, u32), [Vec<u32>; 2]> = HashMap::new();
        for (index, row) in rows.iter().enumerate() {
            let file = modules
                .entry(&row.target.module)
                .or_insert_with(|| self.find_module(&row.target.module))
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
            digest: stubs.digest(),
        }
    }

    /// The source file `module` names, as an import written in the program's entry file would resolve it (the program's own options): idle, saying why, when
    /// it names no file or a file this program did not load (nothing is loaded to find it).
    fn find_module(&self, module: &str) -> Result<Option<P<SourceFile>>, RowState> {
        if module == BUNDLED {
            return Ok(None);
        }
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
                self.program.get_source_file(name).map(Some).ok_or_else(|| {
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
    fn declarations_of(
        &self,
        checker: &mut Checker,
        file: Option<P<SourceFile>>,
        row: &Row,
    ) -> Result<Vec<P<Node>>, RowState> {
        let module = &row.target.module;
        let first = &*row.target.name[0];
        let mut current: Vec<P<Symbol>> = if let Some(file) = file {
            let Some(module_symbol) = file.symbol() else {
                return Err(RowState::Idle(format!(
                    "the module \"{module}\" is a file that is not a module"
                )));
            };
            let mut exports = checker.get_exports_of_module_exported(module_symbol);
            // `export = X`: the module's exports are X's
            if let Some(equals) = exports.iter().find(|s| s.name() == "export=").copied() {
                let target = resolve_alias(checker, equals);
                exports = checker.get_exports_of_module_exported(target);
            }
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

    /// A declaration's file (relative to the root, or as the engine spells it) and its 1-based line.
    fn place_of_node(&self, declaration: P<Node>) -> (String, u32) {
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

fn resolve_alias(checker: &mut Checker, symbol: P<Symbol>) -> P<Symbol> {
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

    fn open() -> Sem {
        Sem::open(&fixture(), Path::new("src/main.ts")).unwrap()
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
        let matched = sem.matched(&mut checker, stubs);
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
        let (sem, stubs) = (open(), user_rows());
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
        let (sem, stubs) = (open(), user_rows());
        let hidden = state_of(&sem, &stubs, "lib/Hidden", "hid");
        assert_eq!(
            places(&hidden),
            [("node_modules/lib/Hidden.d.ts".to_string(), 1)]
        );
    }

    #[test]
    fn a_module_on_disk_that_nothing_imports_is_idle() {
        let (sem, stubs) = (open(), user_rows());
        match state_of(&sem, &stubs, "lib/Unused", "x") {
            RowState::Idle(why) => assert!(why.contains("does not hold"), "{why}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_module_that_resolves_to_nothing_is_idle_with_that_reason() {
        let (sem, stubs) = (open(), user_rows());
        assert_eq!(
            state_of(&sem, &stubs, "nowhere/at-all", "f"),
            RowState::Idle("the module \"nowhere/at-all\" resolves to no file".into())
        );
    }

    #[test]
    fn a_missing_name_is_broken_and_says_which() {
        let (sem, stubs) = (open(), user_rows());
        assert_eq!(
            state_of(&sem, &stubs, "lib/Tools", "nope"),
            RowState::Broken("the module \"lib/Tools\" has no export \"nope\"".into())
        );
        // a missing member says the owner and the member (a table is built from one set of stubs, so another program for these)
        let sem = open();
        let (stubs, problems) = Stubs::none().with(&[(
            "m.toml",
            "format = 1\npackage = \"p\"\n\n[[function]]\nmodule = \"lib\"\nname = \"Svc.nope\"\nflow = [\"arg0 -> return\"]\n",
        )]);
        assert!(problems.is_empty());
        assert_eq!(
            state_of(&sem, &stubs, "lib", "Svc.nope"),
            RowState::Broken("\"Svc\" has no member \"nope\"".into())
        );
    }

    #[test]
    fn overloads_give_every_declaration() {
        let (sem, stubs) = (open(), user_rows());
        let over = state_of(&sem, &stubs, "lib/Tools", "over");
        let lines: Vec<u32> = places(&over).iter().map(|p| p.1).collect();
        assert_eq!(lines, [6, 7, 8]);
    }

    #[test]
    fn a_member_of_an_interface_and_of_a_class_are_found() {
        let (sem, stubs) = (open(), user_rows());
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
        let (sem, stubs) = (open(), user_rows());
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
        let (sem, stubs) = (open(), user_rows());
        let key = state_of(&sem, &stubs, "lib", "Key");
        assert_eq!(
            places(&key),
            [("node_modules/lib/index.d.ts".to_string(), 9)]
        );
        let mut checker = sem.checker().unwrap();
        let matched = sem.matched(&mut checker, &stubs);
        // every declaration in the map belongs to a function row
        for winner in matched.by_declaration.values() {
            let row = &stubs.rows()[winner.row().unwrap() as usize];
            assert_eq!(row.target.kind, TargetKind::Function);
        }
    }

    #[test]
    fn a_count_of_calls_goes_in_the_key_and_not_in_the_match() {
        let (sem, stubs) = (open(), user_rows());
        let keep = state_of(&sem, &stubs, "lib/Tools", "keep()");
        assert_eq!(
            places(&keep),
            [("node_modules/lib/Tools.d.ts".to_string(), 2)]
        );
        let mut checker = sem.checker().unwrap();
        let matched = sem.matched(&mut checker, &stubs);
        let calls: Vec<u32> = matched.by_declaration.keys().map(|k| k.1).collect();
        assert!(calls.contains(&1) && calls.contains(&0));
    }

    #[test]
    fn two_spellings_of_one_declaration_are_one_clash_and_the_first_line_wins() {
        let (sem, stubs) = (open(), user_rows());
        let mut checker = sem.checker().unwrap();
        let matched = sem.matched(&mut checker, &stubs);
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
        let sem = open();
        let text = std::fs::read_to_string(fixture().join("stubs/user-react.toml")).unwrap();
        let (stubs, problems) = Stubs::shipped().with(&[("stubs/user-react.toml", &text)]);
        assert!(problems.is_empty());
        let mut checker = sem.checker().unwrap();
        let matched = sem.matched(&mut checker, &stubs);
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
        let sem = open();
        let stubs = Stubs::shipped();
        let mut checker = sem.checker().unwrap();
        let matched = sem.matched(&mut checker, &stubs);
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
        let (sem, stubs) = (open(), user_rows());
        let before = MATCHES.with(std::cell::Cell::get);
        let mut checker = sem.checker().unwrap();
        let first: *const Matched = sem.matched(&mut checker, &stubs);
        let second: *const Matched = sem.matched(&mut checker, &stubs);
        assert!(std::ptr::eq(first, second));
        assert_eq!(MATCHES.with(std::cell::Cell::get), before + 1);
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "built from one set of stubs")]
    fn stubs_of_another_digest_are_refused_in_a_debug_build() {
        let (sem, stubs) = (open(), user_rows());
        let mut checker = sem.checker().unwrap();
        sem.matched(&mut checker, &stubs);
        sem.matched(&mut checker, &Stubs::none());
    }

    #[test]
    fn a_package_below_the_root_is_found_from_the_program_entry_file() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stubs/match-nested");
        let sem = Sem::open(&root, Path::new("app/src/main.ts")).unwrap();
        let text = std::fs::read_to_string(root.join("rows.toml")).unwrap();
        let (stubs, problems) = Stubs::none().with(&[("rows.toml", &text)]);
        assert!(problems.is_empty(), "{problems:?}");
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
        let (sem, stubs) = (open(), bundled_rows());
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
        let (sem, stubs) = (open(), bundled_rows());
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
}
