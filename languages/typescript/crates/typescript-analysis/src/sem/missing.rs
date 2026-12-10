//! `stubs missing` (S2 step 6): the library functions the project calls that no row describes, and that the calls give a function to or use the value of.
//!
//! Nothing here decides what a library call is, or whether a row describes it: `library_base` and `row_at` (in `stubs.rs`) do, and this file asks them. What it adds is
//! the flags read at a site by syntax (spike 1, `engine/15-stubs.md`), the grouping, and the module a row would name for each group.

use std::collections::{BTreeSet, HashMap};
use std::marker::PhantomData;

use tsrs_ast::{self as ast, Kind, Node, SymbolFlags};
use tsrs_checker::Checker;
use tsrs_core::P;
use tsrs_modulespecifiers::{ModuleSpecifierOptions, UserPreferences, get_module_specifiers};

use super::resolve::declared_name;
use super::stubs::NoRow;
use super::view::{
    arguments_of, expression_of, initializer_of, module_specifier_text, statements_of,
};
use super::{BUNDLED_LIBS, File, Sem};
use crate::stubs::{MissingStub, Origin, Row, Source, Stubs, Target, TargetKind};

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
        let mut found = Vec::new();
        for ((declaration, calls), group) in groups {
            if group.given_function == 0 && group.value_used == 0 {
                continue;
            }
            let written = declared_name(checker, declaration);
            let name = format!("{written}{}", "()".repeat(calls as usize));
            let (module, through_reexport) =
                self.module_of(checker, declaration, &written, calls, &imported);
            found.push(MissingStub {
                module,
                name,
                declaration: self.place_of_node(declaration),
                sites: group.sites,
                given_function: group.given_function,
                value_used: group.value_used,
                through_reexport,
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

    /// The module a row about `declaration` would name, and whether none was found (then it is the declaring file's path).
    ///
    /// A bundled declaration is `typescript:lib`. Otherwise the candidates are what `get_module_specifiers` says for the declaring file from the entry file, then
    /// the bare specifiers of the same package that the project imports; the first one that **a row would match to this declaration** is the answer. That last test
    /// is `declarations_of`, the code `Sem::matched` runs: the module printed is one the rule that reads rows accepts, whatever way it was found.
    fn module_of(
        &self,
        checker: &mut Checker,
        declaration: P<Node>,
        name: &str,
        calls: u32,
        imported: &[String],
    ) -> (String, bool) {
        let Some(node) = ast::get_source_file_of_node(declaration) else {
            return ("?".into(), true);
        };
        let file = File {
            node,
            _sem: PhantomData,
            _one_thread: PhantomData,
        };
        let Some(package) = self.package_of(file) else {
            return (self.place_of(file), true);
        };
        if package == BUNDLED_LIBS {
            return (package, false);
        }
        let mut candidates: Vec<String> = Vec::new();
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
            candidates.extend(
                result
                    .specifiers
                    .into_iter()
                    .filter(|specifier| !specifier.starts_with('.')),
            );
        }
        candidates.extend(
            imported
                .iter()
                .filter(|specifier| {
                    specifier
                        .strip_prefix(package.as_str())
                        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                })
                .cloned(),
        );
        for candidate in candidates {
            let Ok(Some(module_file)) = self.find_module(&candidate) else {
                continue;
            };
            let probe = Row {
                target: Target {
                    kind: TargetKind::Function,
                    package: package.as_str().into(),
                    module: candidate.as_str().into(),
                    name: name.split('.').map(Into::into).collect(),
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
            if self
                .declarations_of(checker, Some(module_file), &probe)
                .is_ok_and(|found| found.contains(&declaration))
            {
                return (candidate, false);
            }
        }
        (self.place_of(file), true)
    }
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
