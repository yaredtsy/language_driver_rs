//! `stubs missing` (S2 step 6): the library functions the project calls that no row describes, and that the calls give a function to or use the value of.
//!
//! Nothing here decides what a library call is, or whether a row describes it: `library_base` and `row_at` (in `stubs.rs`) do, and this file asks them. What it adds is
//! the flags read at a site by syntax (spike 1, `engine/15-stubs.md`), the grouping, and the module a row would name for each group.

use std::collections::{BTreeSet, HashMap};
use std::marker::PhantomData;

use tsrs_ast::{self as ast, Kind, Node, Symbol, SymbolFlags};
use tsrs_checker::Checker;
use tsrs_core::P;
use tsrs_modulespecifiers::{ModuleSpecifierOptions, UserPreferences, get_module_specifiers};

use super::hierarchy::symbol_of_declaration;
use super::resolve::declared_name;
use super::stubs::{Module, NoRow, exports_of_module, resolve_alias};
use super::view::{
    arguments_of, expression_of, initializer_of, module_specifier_text, statements_of,
    string_literal_text,
};
use super::{BUNDLED_LIBS, File, Sem};
use crate::stubs::{MissingStub, Origin, Row, Source, Stubs, Target, TargetKind};

/// What a candidate module exports, read once for the whole run: for each symbol a name of the module stands for (the export, with aliases followed), the
/// names it is exported under. A group looks its own symbols up here instead of walking the module's exports.
struct Indexed {
    from: Module,
    names: HashMap<P<Symbol>, Vec<String>>,
}

/// The index of each candidate module by its specifier, built on first use; `None` is a specifier no module of this program answers to.
type ModuleIndex = HashMap<String, Option<Indexed>>;

/// What one group of sites (one declaration, one count of `()`) has so far.
#[derive(Default)]
struct Group {
    sites: u32,
    given_function: u32,
    value_used: u32,
}

impl Sem {
    /// See `Project::stubs_missing`. One pass over the call expressions of every file of the project; the checker is held for the whole pass, as for `stub_report`.
    pub(crate) fn stubs_missing(&self, stubs: &Stubs) -> Vec<MissingStub> {
        let Some(mut held) = self.checker() else {
            return Vec::new();
        };
        let checker: &mut Checker = &mut held;
        // The map is only filled and then read once; the order of the output is the sort below (rule 9).
        let mut groups: HashMap<(P<Node>, u32), Group> = HashMap::new();
        for file in self.files().filter(|&file| self.is_project_code(file)) {
            let mut pending = vec![file.node.as_node()];
            while let Some(node) = pending.pop() {
                if ast::is_part_of_type_node(node) {
                    continue;
                }
                node.for_each_child(&mut |child| {
                    pending.push(child);
                    false
                });
                if node.kind() != Kind::CallExpression {
                    continue;
                }
                // a library function, no written row, class 3: exactly the answer `NotDescribed` of `row_at`
                if !matches!(self.row_at(checker, stubs, node), Err(NoRow::NotDescribed)) {
                    continue;
                }
                let Ok((declarations, calls)) = self.library_base(checker, node) else {
                    continue;
                };
                let (given, used) = self.flags_at(checker, node);
                let group = groups.entry((declarations[0], calls)).or_default();
                group.sites += 1;
                group.given_function += u32::from(given);
                group.value_used += u32::from(used);
            }
        }
        let imported = self.bare_imports();
        let mut index = ModuleIndex::new();
        let mut found = Vec::new();
        for ((declaration, calls), group) in groups {
            if group.given_function == 0 && group.value_used == 0 {
                continue;
            }
            let written = declared_name(checker, declaration);
            let (module, spelled, no_module) =
                self.module_of(checker, declaration, &written, calls, &imported, &mut index);
            let name = format!("{spelled}{}", "()".repeat(calls as usize));
            found.push(MissingStub {
                module,
                name,
                declaration: self.place_of_node(declaration),
                sites: group.sites,
                given_function: group.given_function,
                value_used: group.value_used,
                no_module,
            });
        }
        // 🦀 `Reverse` flips the order of one key: most sites first, the rest ascending
        found.sort_by(|a, b| {
            (
                std::cmp::Reverse(a.sites),
                &a.module,
                &a.name,
                &a.declaration,
            )
                .cmp(&(
                    std::cmp::Reverse(b.sites),
                    &b.module,
                    &b.name,
                    &b.declaration,
                ))
        });
        found
    }

    /// Spike 1's flags, by syntax at the call: (F or N: an argument is a function or class written in place, or names one of the project's; C or M: the call is
    /// itself called, or a member of it is read). A value held in a name is not followed.
    fn flags_at(&self, checker: &mut Checker, site: P<Node>) -> (bool, bool) {
        let given = arguments_of(site).iter().any(|&argument| {
            is_function_or_class_in_place(argument)
                || self.names_project_function(checker, argument)
        });
        let used = site.parent().is_some_and(|parent| {
            matches!(
                parent.kind(),
                Kind::CallExpression
                    | Kind::PropertyAccessExpression
                    | Kind::ElementAccessExpression
            ) && expression_of(parent) == Some(site)
        });
        (given, used)
    }

    /// `N`: the argument is a name whose declaration is a function or class of the project, or a `const` of the project that holds an arrow, a function, a
    /// class, or a call that was given a function in place.
    fn names_project_function(&self, checker: &mut Checker, argument: P<Node>) -> bool {
        if argument.kind() != Kind::Identifier {
            return false;
        }
        let Some(mut symbol) = checker.get_symbol_at_location_exported(argument) else {
            return false;
        };
        if symbol.flags().intersects(SymbolFlags::Alias) {
            symbol = checker.get_aliased_symbol(symbol);
        }
        symbol.declarations().iter().any(|&declaration| {
            let in_project = ast::get_source_file_of_node(declaration).is_some_and(|node| {
                self.is_project_code(File {
                    node,
                    _sem: PhantomData,
                    _one_thread: PhantomData,
                })
            });
            in_project
                && match declaration.kind() {
                    Kind::FunctionDeclaration | Kind::ClassDeclaration => true,
                    Kind::VariableDeclaration => {
                        initializer_of(declaration).is_some_and(holds_a_function)
                    }
                    _ => false,
                }
        })
    }

    /// The bare module specifiers (`zustand`, `@scope/pkg/sub`) the project's files import or re-export, sorted and once each.
    fn bare_imports(&self) -> Vec<String> {
        let mut found = BTreeSet::new();
        for file in self.files().filter(|&file| self.is_project_code(file)) {
            for &statement in statements_of(file.node.as_node()) {
                if let Some(specifier) = module_specifier_text(statement)
                    .filter(|text| !text.starts_with('.') && !text.starts_with('/'))
                {
                    found.insert(specifier.to_owned());
                }
            }
        }
        found.into_iter().collect()
    }

    /// The index of `module`, built the first time it is asked for. `None` when no module of this program answers to the specifier.
    fn indexed<'i>(
        &self,
        checker: &mut Checker,
        index: &'i mut ModuleIndex,
        module: &str,
    ) -> Option<&'i Indexed> {
        // 🦀 `entry(..).or_insert_with(..)` runs the closure only when the key is missing and hands back a reference into the map; `.as_ref()` turns the
        // `&Option<Indexed>` into `Option<&Indexed>`.
        index
            .entry(module.to_owned())
            .or_insert_with(|| {
                let from = self.module_named(checker, module).ok()?;
                let mut names: HashMap<P<Symbol>, Vec<String>> = HashMap::new();
                if let Some(module_symbol) = from.symbol() {
                    for export in exports_of_module(checker, module_symbol) {
                        let stands_for = resolve_alias(checker, export);
                        let stands_for = checker.get_merged_symbol_exported(stands_for);
                        names
                            .entry(stands_for)
                            .or_default()
                            .push(export.name().to_owned());
                    }
                }
                // the order of the names is the order they are tried in (rule 9): never the table's
                for exported in names.values_mut() {
                    exported.sort();
                    exported.dedup();
                }
                Some(Indexed { from, names })
            })
            .as_ref()
    }

    /// The module and name a row about `declaration` would write, and whether none was found (then the module is the declaring file's path and the name is
    /// the declared one).
    ///
    /// A bundled declaration is `typescript:lib`. Otherwise (module, name) pairs are tried in a fixed order and the first one that **a row would match to this
    /// declaration** wins; that test is `declarations_of`, the code `Sem::matched` runs, so what is printed is what the rule that reads rows accepts.
    /// Modules: what `get_module_specifiers` says for the declaring file from the entry file (the non-relative answers); the `declare module "x"` the declaration is
    /// in; the project's bare imports of the declaration's package; every other bare import of the project, sorted (a package that re-exports another's function, a
    /// workspace package that has no package of its own). Names, for each module: the declared name; that name with its leading parts dropped one at a time
    /// (`React.useState` is `useState`); then, for each export of the module that stands for the declaration's outermost named part, the export's name and the
    /// rest (`_await` is exported as `await`). The walk over the exports is last because it is the dearest.
    fn module_of(
        &self,
        checker: &mut Checker,
        declaration: P<Node>,
        name: &str,
        calls: u32,
        imported: &[String],
        index: &mut ModuleIndex,
    ) -> (String, String, bool) {
        let Some(node) = ast::get_source_file_of_node(declaration) else {
            return ("?".into(), name.to_owned(), true);
        };
        let file = File {
            node,
            _sem: PhantomData,
            _one_thread: PhantomData,
        };
        let package = self.package_of(file);
        if package.as_deref() == Some(BUNDLED_LIBS) {
            return (BUNDLED_LIBS.to_owned(), name.to_owned(), false);
        }
        let mut modules: Vec<String> = Vec::new();
        if let (Some(module_symbol), Some(entry)) =
            (node.symbol(), self.program.get_source_file(&self.entry))
        {
            let result = get_module_specifiers(
                module_symbol,
                &mut *checker,
                &self.program.options(),
                entry,
                self.program,
                &UserPreferences::default(),
                ModuleSpecifierOptions::default(),
                false,
            );
            modules.extend(
                result
                    .specifiers
                    .into_iter()
                    // a path through a nested `node_modules` (`b/node_modules/a`) is where the file is, not a name anyone imports
                    .filter(|specifier| {
                        !specifier.starts_with('.') && !specifier.contains("node_modules/")
                    }),
            );
        }
        if let Some(ambient) = ambient_module_of(declaration) {
            modules.push(ambient.to_owned());
        }
        let of_package = |specifier: &&String| {
            package.as_deref().is_some_and(|package| {
                specifier
                    .strip_prefix(package)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            })
        };
        modules.extend(imported.iter().filter(of_package).cloned());
        modules.extend(imported.iter().filter(|s| !of_package(s)).cloned());
        // each module once, in the order tried
        let mut seen = BTreeSet::new();
        modules.retain(|module| seen.insert(module.clone()));

        let parts: Vec<&str> = name.split('.').collect();
        // The symbol of each part of the name: the classes, interfaces and namespaces around the declaration, outermost first, then the declaration itself. When
        // the count does not match the name's parts (a name the rule spelled otherwise), the parts have no symbols and only the walk below can find the module.
        let nodes = named_chain(declaration);
        let symbols: Vec<Option<P<Symbol>>> = if nodes.len() == parts.len() {
            nodes
                .into_iter()
                .map(|node| {
                    symbol_of_declaration(checker, node)
                        .map(|symbol| checker.get_merged_symbol_exported(symbol))
                })
                .collect()
        } else {
            vec![None; parts.len()]
        };
        let package = package.unwrap_or_default();
        let matches = |checker: &mut Checker, from: Module, module: &str, written: &[&str]| {
            let probe = Row {
                target: Target {
                    kind: TargetKind::Function,
                    package: package.as_str().into(),
                    module: module.into(),
                    name: written.iter().map(|&part| part.into()).collect(),
                    calls,
                },
                origin: Origin {
                    source: Source::User,
                    file: "".into(),
                    line: 0,
                },
                flow: Vec::new(),
                wraps: Vec::new(),
                keeps: Vec::new(),
            };
            self.declarations_of(checker, from, &probe)
                .is_ok_and(|found| found.contains(&declaration))
        };
        // Pass 1, every module: the declared name, then with its leading parts dropped one at a time. A name is only tried in a module whose index says that
        // the symbol of that part is exported there under that very name; `declarations_of` then has the last word.
        for module in &modules {
            let Some(indexed) = self.indexed(checker, index, module) else {
                continue;
            };
            let from = indexed.from;
            for start in 0..parts.len() {
                let exported = symbols[start]
                    .and_then(|symbol| indexed.names.get(&symbol))
                    .is_some_and(|names| names.iter().any(|name| name == parts[start]));
                if exported && matches(checker, from, module, &parts[start..]) {
                    return (module.clone(), parts[start..].join("."), false);
                }
            }
        }
        // Pass 2, every module: an export that stands for the outermost part, spelled by its own name and the rest.
        if let Some(outermost) = symbols[0] {
            for module in &modules {
                let Some(indexed) = self.indexed(checker, index, module) else {
                    continue;
                };
                let from = indexed.from;
                let Some(names) = indexed.names.get(&outermost).cloned() else {
                    continue;
                };
                for export in names.iter().filter(|name| *name != parts[0]) {
                    let mut spelled: Vec<&str> = vec![export];
                    spelled.extend(&parts[1..]);
                    if matches(checker, from, module, &spelled) {
                        return (module.clone(), spelled.join("."), false);
                    }
                }
            }
        }
        (self.place_of(file), name.to_owned(), true)
    }
}

/// The module named by the `declare module "x" { … }` around a declaration, if it is in one.
fn ambient_module_of(declaration: P<Node>) -> Option<&'static str> {
    let mut parent = declaration.parent();
    while let Some(node) = parent {
        if node.kind() == Kind::ModuleDeclaration
            && let Some(literal) = node.name().and_then(string_literal_text)
        {
            return Some(literal);
        }
        parent = node.parent();
    }
    None
}

/// The nodes a declaration's name is made of, outermost first: the classes, interfaces and namespaces with an identifier name around it (the rule
/// `qualified_name` qualifies by), then the declaration itself.
fn named_chain(declaration: P<Node>) -> Vec<P<Node>> {
    let mut chain = vec![declaration];
    let mut parent = declaration.parent();
    while let Some(node) = parent {
        if matches!(
            node.kind(),
            Kind::ClassDeclaration
                | Kind::ClassExpression
                | Kind::InterfaceDeclaration
                | Kind::ModuleDeclaration
        ) && node.name().is_some_and(ast::is_identifier)
        {
            chain.push(node);
        }
        parent = node.parent();
    }
    chain.reverse();
    chain
}

fn is_function_or_class_in_place(node: P<Node>) -> bool {
    matches!(
        node.kind(),
        Kind::ArrowFunction | Kind::FunctionExpression | Kind::ClassExpression
    )
}

/// An initializer that makes a function of its own: an arrow, a function, a class, or a call that was given one in place.
fn holds_a_function(initializer: P<Node>) -> bool {
    is_function_or_class_in_place(initializer)
        || (initializer.kind() == Kind::CallExpression
            && arguments_of(initializer)
                .iter()
                .any(|&argument| is_function_or_class_in_place(argument)))
}
