//! The outline: which nodes are defs, and each one's qualname. The rules are `docs/03-typescript/03-ts1-outline.md` §2–§4 and, once
//! TypeScript is tagged, `languages/typescript/docs/qualnames.md`. **Qualnames are stored in users' files: never change how an
//! existing kind of def is named.**

use analyzer_core::edit::{MarkerStyle, Placement};
use analyzer_core::outline::{Def, DefKind, Outline, SyntaxError};
use analyzer_core::text::Span;

use crate::Dialect;
use crate::FormerName;
use crate::marker;
use crate::sem::{NodeKind, Parsed, RawNode, with_parsed};

pub(crate) fn outline(text: &str, dialect: Dialect, style: MarkerStyle<'_>) -> Outline {
    outline_with_nodes(text, dialect, style).0
}

/// `outline`, and with each def the span of the syntax node it names (`Walker::enter`'s `node`), in the order of `Outline::defs`.
pub(crate) fn outline_with_nodes(
    text: &str,
    dialect: Dialect,
    style: MarkerStyle<'_>,
) -> (Outline, Vec<Span>) {
    with_parsed(text, dialect, |p| {
        let mut errors: Vec<(Span, String)> = p.syntax_errors();
        errors.sort_by_key(|(range, _)| *range);
        let Walked {
            mut defs, nodes, ..
        } = walk(p, text, style);
        for def in &mut defs {
            def.syntax_error = errors.iter().any(|(range, _)| overlaps(*range, def.range));
            def.marker = match style.placement {
                Placement::Docstring => {
                    marker::marker_of(text, &p.above(def.range.start), style.label)
                }
                // a placement this analyzer does not build reads nothing
                _ => None,
            };
        }
        let mut outline = Outline::default();
        outline.defs = defs;
        outline.syntax_errors = errors
            .into_iter()
            .map(|(range, message)| SyntaxError::new(range, message))
            .collect();
        (outline, nodes)
    })
}

/// What the walk found.
struct Walked {
    /// The defs of a parsed file, in source order, parents first. `syntax_error` and `marker` are not filled in yet.
    defs: Vec<Def>,
    /// One per def, same order: the span of the node the def names.
    nodes: Vec<Span>,
    /// One per def, same order: what the naming rule before W1 gave it (its qualname, and its parent as an index into `defs`). `None` for a def
    /// that rule did not have: a wrapped function.
    former: Vec<Option<(String, Option<usize>)>>,
}

/// `text` and `style` are for a holder's marker (D78): whether a wrapped function whose body does nothing is a def depends on it.
fn walk(p: &Parsed<'_>, text: &str, style: MarkerStyle<'_>) -> Walked {
    let mut walker = Walker {
        p,
        text,
        style,
        top_level: p.top_level_names(),
        stack: Vec::new(),
        defs: Vec::new(),
        nodes: Vec::new(),
        former: Vec::new(),
    };
    walker.statements(&p.statements(p.root()));
    Walked {
        defs: walker.defs,
        nodes: walker.nodes,
        former: walker.former,
    }
}

/// For each def of `outline(text, …)` that the naming rule before W1 also had (one whose `wrappers` is empty), in the order of `defs`: what that
/// rule called it. See `crate::former_names`.
pub(crate) fn former_names(
    text: &str,
    dialect: Dialect,
    style: MarkerStyle<'_>,
) -> Vec<FormerName> {
    with_parsed(text, dialect, |p| {
        walk(p, text, style)
            .former
            .into_iter()
            .enumerate()
            .filter_map(|(def, former)| {
                let (qualname, parent) = former?;
                Some(FormerName::new(def, qualname, parent))
            })
            .collect()
    })
}

/// Is `def` a def of this text: one with the same qualname and the same range? A def from the outline of another text (an older version of
/// the file) is not, even when a def of that name is still there: its offsets point somewhere else now.
pub(crate) fn has_def(p: &Parsed<'_>, text: &str, style: MarkerStyle<'_>, def: &Def) -> bool {
    walk(p, text, style)
        .defs
        .iter()
        .any(|d| d.range == def.range && d.qualname == def.qualname)
}

/// Does a def start at byte `start`?
pub(crate) fn starts_def(p: &Parsed<'_>, text: &str, style: MarkerStyle<'_>, start: u32) -> bool {
    walk(p, text, style)
        .defs
        .iter()
        .any(|d| d.range.start == start)
}

/// Does a parse error touch a def? "When unsure, flag more": an empty error range counts as one byte, so an error at a def's first byte is in it.
fn overlaps(error: Span, def: Span) -> bool {
    error.start < def.end && error.end.max(error.start + 1) > def.start
}

/// An enclosing def while the walk is inside it.
struct Frame {
    qualname: String,
    /// Index into `Walker::defs`; `None` for a name that is not a def (an object literal that holds methods).
    index: Option<usize>,
    /// A function's locals are joined with `.<locals>.`, a container's members with `.`.
    is_function: bool,
    /// What the naming rule before W1 sees at this point of the stack. A frame that rule had carries its own; a frame it did not have (a
    /// wrapping shape, D79, and the arrow of a D21 property, D80) carries a copy of the one under it, so that what is inside is named as if the
    /// frame were not there. `None` while that rule would have had no frame at all.
    former: Option<Former>,
}

/// The name and parent a def would get from the naming rule before W1, looking down from a frame.
#[derive(Clone)]
struct Former {
    qualname: String,
    is_function: bool,
    /// The def a def written here would have as its parent under that rule: the nearest frame it had that is a def.
    index: Option<usize>,
}

/// The name of an object literal that a `const` holds (or that is nested in one), where its arrows are defs (D21): its qualname, and the
/// qualname the naming rule before W1 gave it.
struct Scope {
    name: String,
    former: String,
}

/// The holder of a wrapped function: what names its def.
struct Holder {
    /// The def's name as written (the key, the variable, the property).
    name: String,
    qualname: String,
    kind: DefKind,
    /// The whole def: the statement, the declarator or the property.
    range: Span,
    name_range: Span,
}

/// A holder's value that has the wrapping shape (`Walker::wrapped`).
struct Wrapped {
    /// The anonymous arrow or function expression, the def's node.
    function: RawNode,
    /// The callees of the calls on the way down to the function, outermost first, without any argument list (`Effect.fn`; `memo`, `forwardRef`).
    wrappers: Vec<String>,
    /// Filter (c): the function's body does something.
    does_something: bool,
}

/// What a property of an object literal holds, when it holds a def (`Walker::member_of`).
enum Member {
    /// An arrow or function expression, in a literal a `const` holds (D21).
    Arrow,
    /// The wrapping shape (D76), in any literal (D87 (1)).
    Wrapped(Wrapped),
    /// An arrow or function expression, in a literal that is given back (D87 (2)).
    GivenBack,
}

struct Walker<'p, 'a> {
    p: &'p Parsed<'a>,
    text: &'p str,
    style: MarkerStyle<'p>,
    /// The names the file binds at its top level (filter (b)), collected once.
    top_level: Vec<String>,
    stack: Vec<Frame>,
    defs: Vec<Def>,
    /// One per def, same order: the span of the node the def names.
    nodes: Vec<Span>,
    /// One per def, same order: the former name and parent (`Walked::former`).
    former: Vec<Option<(String, Option<usize>)>>,
}

/// What a def is, as far as naming goes.
struct Entry {
    name: String,
    kind: DefKind,
    is_function: bool,
    range: Span,
    name_range: Span,
    params: Vec<String>,
    /// The node the def names, which is not always the node `range` starts at: an overloaded def's range runs from its first signature, and
    /// the node is its implementation; `const f = () => {}` has the whole statement as its range, and the node is the arrow. It is the
    /// function-like node whose body is the def's body, the class, or the declaration of a def with no body.
    node: Span,
}

impl Walker<'_, '_> {
    /// Push a def (before its children, so the list is pre-order: parents first, in source order) and open its frame.
    fn enter(&mut self, e: Entry) {
        let qualname = self.qualname_of(&e.name);
        let former = self.former_of(&e.name);
        let is_function = e.is_function;
        self.add(e, qualname.clone(), Some(former.clone()));
        let index = self.defs.len() - 1;
        self.stack.push(Frame {
            qualname,
            index: Some(index),
            is_function,
            former: Some(Former {
                qualname: former,
                is_function,
                index: Some(index),
            }),
        });
    }

    /// Push a def under `qualname`, with no frame. `former` is the qualname the naming rule before W1 gave it, `None` for a def that rule did not
    /// have. Its parent is the nearest frame that is a def, and its former parent the one that rule gave.
    fn add(&mut self, e: Entry, qualname: String, former: Option<String>) {
        let mut def = Def::new(qualname, e.name, e.kind, e.range, e.name_range);
        def.parent = self.stack.iter().rev().find_map(|f| f.index);
        def.params = e.params;
        self.defs.push(def);
        self.nodes.push(e.node);
        let parent = self.former_parent();
        self.former.push(former.map(|name| (name, parent)));
    }

    /// Open a name that is not a def, so that what is inside is named under it: `api` in `const api = { load() {} }`.
    fn enter_container(&mut self, name: &str) {
        let qualname = self.qualname_of(name);
        let former = Former {
            qualname: self.former_of(name),
            is_function: false,
            index: self.former_parent(),
        };
        self.stack.push(Frame {
            qualname,
            index: None,
            is_function: false,
            former: Some(former),
        });
    }

    /// Open a frame the naming rule before W1 did not have (a wrapping shape, D79; the arrow of a D21 property, D80): named `qualname`, it holds
    /// `index` when its function is a def. What is inside is named under it, and under the former rule as if it were not there.
    fn enter_new(&mut self, qualname: String, index: Option<usize>) {
        let former = self.stack.last().and_then(|f| f.former.clone());
        self.stack.push(Frame {
            qualname,
            index,
            is_function: true,
            former,
        });
    }

    fn qualname_of(&self, name: &str) -> String {
        match self.stack.last() {
            None => name.to_owned(),
            Some(parent) if parent.is_function => format!("{}.<locals>.{name}", parent.qualname),
            Some(parent) => format!("{}.{name}", parent.qualname),
        }
    }

    /// `qualname_of`, by the naming rule before W1.
    fn former_of(&self, name: &str) -> String {
        match self.stack.last().and_then(|f| f.former.as_ref()) {
            None => name.to_owned(),
            Some(parent) if parent.is_function => format!("{}.<locals>.{name}", parent.qualname),
            Some(parent) => format!("{}.{name}", parent.qualname),
        }
    }

    /// The parent a def written here had under the naming rule before W1.
    fn former_parent(&self) -> Option<usize> {
        self.stack
            .last()
            .and_then(|f| f.former.as_ref())
            .and_then(|f| f.index)
    }

    fn leave(&mut self) {
        self.stack.pop();
    }

    /// A list of statements. Overload signatures followed by their implementation are one def, so the list is walked with a window.
    fn statements(&mut self, nodes: &[RawNode]) {
        let mut i = 0;
        while i < nodes.len() {
            let n = nodes[i];
            if self.p.kind(n) == NodeKind::FunctionDeclaration {
                i += self.function_group(&nodes[i..]);
            } else {
                self.visit(n);
                i += 1;
            }
        }
    }

    /// Anything that is not itself a def: look inside it for defs.
    fn visit(&mut self, n: RawNode) {
        match self.p.kind(n) {
            NodeKind::SourceFile | NodeKind::ModuleBlock => self.statements(&self.p.statements(n)),
            NodeKind::FunctionDeclaration => {
                self.function_group(&[n]);
            }
            NodeKind::ClassDeclaration | NodeKind::ClassExpression => self.class(n),
            NodeKind::FunctionExpression => self.function_expression(n),
            NodeKind::VariableStatement => self.variable_statement(n),
            NodeKind::ObjectLiteral => self.object_literal(n, None, None, false),
            // `return { … }` and `(…) => ({ … })`: the literal is given back (D87 (2)); everything else under them is searched as before
            NodeKind::ReturnStatement => {
                let operand = self.p.expression(n);
                for child in self.p.children(n) {
                    if Some(child) == operand {
                        self.visit_given_back(child);
                    } else {
                        self.visit(child);
                    }
                }
            }
            NodeKind::ArrowFunction => self.arrow(n),
            NodeKind::InterfaceDeclaration => self.interface(n),
            NodeKind::EnumDeclaration => self.leaf(n, DefKind::Enum),
            NodeKind::TypeAliasDeclaration => self.leaf(n, DefKind::Type),
            NodeKind::ModuleDeclaration => self.module(n),
            NodeKind::ExportAssignment => match self.p.expression(n) {
                // `export default { load() {} }`: the literal is named like a default function
                Some(e) if self.p.kind(e) == NodeKind::ObjectLiteral => {
                    self.object_literal(e, Some("default".to_owned()), None, false);
                }
                Some(e) => self.visit(e),
                None => {}
            },
            _ if self.p.kind(n) == NodeKind::Other && !self.p.statements(n).is_empty() => {
                // a block, a case clause: the block adds nothing to a name
                self.statements(&self.p.statements(n));
            }
            _ => {
                for child in self.p.children(n) {
                    self.visit(child);
                }
            }
        }
    }

    fn name_text(&self, name: RawNode) -> Option<String> {
        Some(spell_name(self.p.slice(self.p.span(name))?))
    }

    /// The name of a declaration and the range to reveal: its name token, or `default` for `export default` without one.
    fn name_of(&self, n: RawNode) -> Option<(String, Span)> {
        if let Some(name) = self.p.name(n) {
            let text = self.name_text(name)?;
            return Some((text, self.p.span(name)));
        }
        if self.p.modifiers(n).default {
            let range = self.p.default_keyword(n).unwrap_or_else(|| self.p.span(n));
            return Some(("default".to_owned(), range));
        }
        None
    }

    /// How many nodes of `group` were taken. A run of same-name function declarations whose last one has a body is one def (the
    /// implementation) and is taken whole; a run with no implementation (a `.d.ts`) is one def per signature.
    fn function_group(&mut self, group: &[RawNode]) -> usize {
        let first = group[0];
        let Some((name, _)) = self.name_of(first) else {
            // an anonymous declaration (a syntax error): no def, but look inside
            self.function_body(first);
            return 1;
        };
        let run = group
            .iter()
            .take_while(|&&n| {
                self.p.kind(n) == NodeKind::FunctionDeclaration
                    && self.name_of(n).is_some_and(|(other, _)| other == name)
            })
            .count();
        let last = group[run - 1];
        let folds = run > 1
            && self.p.body(last).is_some()
            && group[..run - 1].iter().all(|&n| self.p.body(n).is_none());
        let (taken, imp) = if folds { (run, last) } else { (1, first) };
        let (_, name_range) = self.name_of(imp).expect("the name was found above");
        self.enter(Entry {
            name,
            kind: DefKind::Function,
            is_function: true,
            range: Span::new(self.p.span(first).start, self.p.span(imp).end),
            name_range,
            params: self.p.params(imp),
            node: self.p.span(imp),
        });
        self.function_body(imp);
        self.leave();
        taken
    }

    /// Look for defs inside a function's body. Parameters are not searched.
    fn function_body(&mut self, f: RawNode) {
        if let Some(body) = self.p.body(f) {
            if self.p.kind(f) == NodeKind::ArrowFunction {
                self.visit_given_back(body);
            } else {
                self.visit(body);
            }
        }
    }

    /// An arrow that is not a def of its own (or whose def was made by the caller): search it as `visit` always did, with one difference: a body
    /// that is an object literal is given back.
    fn arrow(&mut self, n: RawNode) {
        let body = self.p.body(n);
        for child in self.p.children(n) {
            if Some(child) == body {
                self.visit_given_back(child);
            } else {
                self.visit(child);
            }
        }
    }

    /// **Where "given back" is decided (D87 (2)), with `visit`'s `ReturnStatement` arm and `arrow`**: `n` is the operand of a `return` or the body of an
    /// arrow. When it is an object literal (through `as`, `satisfies`, `<T>`, parentheses) the literal is given back; anything else is searched as
    /// `visit` does.
    fn visit_given_back(&mut self, n: RawNode) {
        match self.p.kind(n) {
            NodeKind::ObjectLiteral => self.object_literal(n, None, None, true),
            NodeKind::AsExpression
            | NodeKind::SatisfiesExpression
            | NodeKind::TypeAssertion
            | NodeKind::ParenthesizedExpression => {
                let inner = self.p.expression(n);
                for child in self.p.children(n) {
                    if Some(child) == inner {
                        self.visit_given_back(child);
                    } else {
                        self.visit(child);
                    }
                }
            }
            _ => self.visit(n),
        }
    }

    fn class(&mut self, n: RawNode) {
        let Some((name, name_range)) = self.name_of(n) else {
            // an anonymous class expression adds nothing to a name: its methods are named from what is around it
            self.members(&self.p.members(n));
            return;
        };
        self.enter(Entry {
            name,
            kind: DefKind::Class,
            is_function: false,
            range: self.p.span(n),
            name_range,
            params: Vec::new(),
            node: self.p.span(n),
        });
        self.members(&self.p.members(n));
        self.leave();
    }

    /// The members of a class. Overloaded methods fold the same way overloaded functions do.
    fn members(&mut self, members: &[RawNode]) {
        let mut i = 0;
        while i < members.len() {
            let m = members[i];
            i += match self.p.kind(m) {
                NodeKind::MethodDeclaration => self.method_group(&members[i..]),
                NodeKind::Constructor => {
                    self.constructor(m);
                    1
                }
                NodeKind::GetAccessor | NodeKind::SetAccessor => {
                    self.accessor(m);
                    1
                }
                NodeKind::PropertyDeclaration => {
                    self.property(m);
                    1
                }
                NodeKind::ClassStaticBlock => {
                    // not a def: what is inside belongs to the class (its body is a child, not `body()`)
                    self.visit(m);
                    1
                }
                _ => 1,
            };
        }
    }

    fn method_group(&mut self, group: &[RawNode]) -> usize {
        let first = group[0];
        let Some((name, _)) = self.name_of(first) else {
            self.function_body(first);
            return 1;
        };
        let run = group
            .iter()
            .take_while(|&&n| {
                self.p.kind(n) == NodeKind::MethodDeclaration
                    && self.name_of(n).is_some_and(|(other, _)| other == name)
            })
            .count();
        let last = group[run - 1];
        let folds = run > 1
            && self.p.body(last).is_some()
            && group[..run - 1].iter().all(|&n| self.p.body(n).is_none());
        let (taken, imp) = if folds { (run, last) } else { (1, first) };
        let (_, name_range) = self.name_of(imp).expect("the name was found above");
        self.enter(Entry {
            name,
            kind: DefKind::Method,
            is_function: true,
            range: Span::new(self.p.span(first).start, self.p.span(imp).end),
            name_range,
            params: self.p.params(imp),
            node: self.p.span(imp),
        });
        self.function_body(imp);
        self.leave();
        taken
    }

    fn accessor(&mut self, n: RawNode) {
        let Some((name, name_range)) = self.name_of(n) else {
            return;
        };
        self.enter(Entry {
            name,
            kind: DefKind::Method,
            is_function: true,
            range: self.p.span(n),
            name_range,
            params: self.p.params(n),
            node: self.p.span(n),
        });
        self.function_body(n);
        self.leave();
    }

    /// `constructor` has no name node: its name is the keyword, found in the member's own text (a constructor takes no decorator, and
    /// no modifier contains the word).
    fn constructor(&mut self, n: RawNode) {
        let range = self.p.span(n);
        let text = self.p.slice(range).unwrap_or("");
        let at = text.find("constructor").unwrap_or(0) as u32;
        let name_range = Span::new(
            range.start + at,
            range.start + at + "constructor".len() as u32,
        );
        self.enter(Entry {
            name: "constructor".to_owned(),
            kind: DefKind::Method,
            is_function: true,
            range,
            name_range,
            params: self.p.params(n),
            node: range,
        });
        self.function_body(n);
        self.leave();
    }

    /// A named function expression is a def named by its own name: `run(function step() {})`. An anonymous one is not: its body belongs to
    /// the def around it.
    fn function_expression(&mut self, n: RawNode) {
        let Some((name, name_range)) = self.name_of(n) else {
            self.function_body(n);
            return;
        };
        self.enter(Entry {
            name,
            kind: DefKind::Function,
            is_function: true,
            range: self.p.span(n),
            name_range,
            params: self.p.params(n),
            node: self.p.span(n),
        });
        self.function_body(n);
        self.leave();
    }

    /// An arrow, function expression or class expression with no name of its own (the only kind a variable can name).
    fn is_anonymous_callable(&self, n: RawNode) -> bool {
        matches!(
            self.p.kind(n),
            NodeKind::ArrowFunction | NodeKind::FunctionExpression | NodeKind::ClassExpression
        ) && self.p.name(n).is_none()
    }

    /// Define `init`, an anonymous arrow / function / class expression, under `name`. `range` is the whole def.
    fn named_expression(&mut self, init: RawNode, name: RawNode, is_member: bool, range: Span) {
        let Some(text) = self.name_text(name) else {
            return;
        };
        let name_range = self.p.span(name);
        if self.p.kind(init) == NodeKind::ClassExpression {
            self.enter(Entry {
                name: text,
                kind: DefKind::Class,
                is_function: false,
                range,
                name_range,
                params: Vec::new(),
                node: self.p.span(init),
            });
            self.members(&self.p.members(init));
        } else {
            self.enter(Entry {
                name: text,
                kind: if is_member {
                    DefKind::Method
                } else {
                    DefKind::Function
                },
                is_function: true,
                range,
                name_range,
                params: self.p.params(init),
                node: self.p.span(init),
            });
            self.function_body(init);
        }
        self.leave();
    }

    /// `const f = () => {}`: the def is the whole statement when it declares one variable, otherwise just the declarator. Only `const`
    /// names a function: a `let` can be reassigned, so its name is not stable (the engine's rule too).
    fn variable_statement(&mut self, n: RawNode) {
        let declarations = self.p.declarations(n);
        let single = declarations.len() == 1;
        for d in declarations {
            let range = if single {
                self.p.span(n)
            } else {
                self.p.span(d)
            };
            let name = self
                .p
                .name(d)
                .filter(|&nm| self.p.kind(nm) == NodeKind::Identifier);
            match (self.p.initializer(d), name) {
                (Some(init), Some(nm))
                    if self.p.is_const(d) && self.is_anonymous_callable(init) =>
                {
                    self.named_expression(init, nm, false, range);
                }
                (Some(init), _) if self.p.kind(init) == NodeKind::ObjectLiteral => {
                    let name = name.and_then(|nm| self.name_text(nm));
                    // only a `const` gives its literal's arrows a stable name (D21)
                    let scope = name
                        .as_ref()
                        .filter(|_| self.p.is_const(d))
                        .map(|name| self.scope_of(name));
                    self.object_literal(init, name, scope, false);
                }
                // `const api = { … } as const`: its methods are named without the variable, as they always were (frozen); its arrows are named with it
                (Some(init), Some(nm)) if self.p.is_const(d) && self.wraps_object_literal(init) => {
                    let literal = self.unwrapped(init);
                    let scope = self.name_text(nm).map(|name| self.scope_of(&name));
                    self.object_literal(literal, None, scope, false);
                }
                (Some(init), _) => {
                    // `const record = Effect.fn("x")(function* () { … })`: the wrapping shape (D76). Only a `const` with a plain name holds it
                    if let Some(nm) = name.filter(|_| self.p.is_const(d))
                        && let Some(text) = self.name_text(nm)
                    {
                        let holder = Holder {
                            qualname: self.qualname_of(&text),
                            name: text,
                            kind: DefKind::Function,
                            range,
                            name_range: self.p.span(nm),
                        };
                        if self.wrapped_holder(init, holder) {
                            continue;
                        }
                    }
                    self.visit(init);
                }
                (None, _) => {}
            }
        }
    }

    /// `handle = () => {}` in a class: a method, named like one. Only a plain identifier names it (the engine's rule: a private or
    /// computed name is not accepted).
    fn property(&mut self, n: RawNode) {
        let Some(init) = self.p.initializer(n) else {
            return;
        };
        let name = self
            .p
            .name(n)
            .filter(|&nm| self.p.kind(nm) == NodeKind::Identifier);
        match name {
            Some(nm) if self.is_anonymous_callable(init) => {
                let range = self.p.span(n);
                self.named_expression(init, nm, true, range);
            }
            _ if self.p.kind(init) == NodeKind::ObjectLiteral => {
                let name = self.p.name(n).and_then(|nm| self.name_text(nm));
                self.object_literal(init, name, None, false);
            }
            _ => {
                // `handle = useCallback(() => { … }, [])`: the wrapping shape, held by a class property (D76)
                if let Some(nm) = name
                    && let Some(text) = self.name_text(nm)
                {
                    let holder = Holder {
                        qualname: self.qualname_of(&text),
                        name: text,
                        kind: DefKind::Method,
                        range: self.p.span(n),
                        name_range: self.p.span(nm),
                    };
                    if self.wrapped_holder(init, holder) {
                        return;
                    }
                }
                self.visit(init);
            }
        }
    }

    /// The methods and accessors of an object literal are defs (the engine resolves calls to them). The literal is named by the variable
    /// or property that holds it, so `api.load`; an anonymous one adds nothing. `scope` is where its arrow and function properties are defs
    /// (D21): the name of the literal, when it is the initializer of a `const` or nested in one, and `None` everywhere else. `given_back` is
    /// whether a function gives the literal back, or a literal that is (D87 (2)); only `visit_given_back` and a property value of such a literal
    /// set it.
    fn object_literal(
        &mut self,
        n: RawNode,
        name: Option<String>,
        scope: Option<Scope>,
        given_back: bool,
    ) {
        if let Some(name) = &name {
            self.enter_container(name);
        }
        for m in self.p.members(n) {
            match self.p.kind(m) {
                NodeKind::MethodDeclaration => {
                    self.method_group(&[m]);
                }
                NodeKind::GetAccessor | NodeKind::SetAccessor => self.accessor(m),
                NodeKind::PropertyAssignment => {
                    self.property_assignment(m, scope.as_ref(), given_back);
                }
                _ => self.visit(m),
            }
        }
        if name.is_some() {
            self.leave();
        }
    }

    /// **The one place that says which property of an object literal holds a def** (D21, D87). `init` is the property's value, whose key names a
    /// def. A function a `const` literal holds (`scope`): `Arrow`. A wrapping shape (D76), in any literal: `Wrapped`. An arrow or anonymous function
    /// of a literal that is given back: `GivenBack`.
    fn member_of(&self, init: RawNode, scope: Option<&Scope>, given_back: bool) -> Option<Member> {
        if scope.is_some() && self.is_function_value(init) {
            Some(Member::Arrow)
        } else if let Some(wrapped) = self.wrapped(init) {
            Some(Member::Wrapped(wrapped))
        } else if given_back && self.is_function_value(init) {
            Some(Member::GivenBack)
        } else {
            None
        }
    }

    /// `key: value` in an object literal: a nested literal is named by the key; `member_of` says whether the value is a def; anything else is
    /// searched for named expressions.
    fn property_assignment(&mut self, n: RawNode, scope: Option<&Scope>, given_back: bool) {
        let Some(init) = self.p.initializer(n) else {
            return;
        };
        let key = self.p.name(n);
        let key_text = key.and_then(|k| self.name_text(k));
        let key_def = key.filter(|&k| self.names_a_def(k));
        // a nested literal's arrows are named under this key; a computed key has no stable name, so nothing under it is a def
        let nested_scope = scope
            .zip(key_text.as_deref())
            .filter(|_| key_def.is_some())
            .map(|(scope, key)| Scope {
                name: format!("{}.{key}", scope.name),
                former: format!("{}.{key}", scope.former),
            });
        let nested_back = given_back && key_def.is_some();
        if self.p.kind(init) == NodeKind::ObjectLiteral {
            self.object_literal(init, key_text, nested_scope, nested_back);
            return;
        }
        let member = key_def.and_then(|key| Some((key, self.member_of(init, scope, given_back)?)));
        if let Some((key, member)) = member {
            match member {
                Member::Arrow => {
                    if let Some(scope) = scope {
                        self.property_arrow(n, key, init, scope);
                    }
                }
                Member::Wrapped(wrapped) => self.wrapped_property(n, key, init, wrapped, scope),
                Member::GivenBack => self.given_back_arrow(n, key, init),
            }
        } else if (nested_scope.is_some() || nested_back) && self.wraps_object_literal(init) {
            // a wrapped nested literal: its methods are named as they always were, anonymously
            self.object_literal(self.unwrapped(init), None, nested_scope, nested_back);
        } else {
            self.visit(init);
        }
    }

    /// `load: () => {}` in an object literal that has a scope (D21): a method, named under the literal. It opens a frame, like any function (D80):
    /// what is inside the arrow (a named function, a class, a method of a literal it returns) is named under it, `api.load.<locals>.h`, and has it
    /// as its parent. Before `typescript-v0.5.0` it opened none, and `h` was `api.h`: the former name keeps that.
    fn property_arrow(&mut self, n: RawNode, key: RawNode, init: RawNode, scope: &Scope) {
        let Some(text) = self.name_text(key) else {
            return;
        };
        let qualname = format!("{}.{text}", scope.name);
        let former = format!("{}.{text}", scope.former);
        self.add(
            Entry {
                name: text,
                kind: DefKind::Method,
                is_function: true,
                range: self.p.span(n),
                name_range: self.p.span(key),
                params: self.p.params(init),
                node: self.p.span(init),
            },
            qualname.clone(),
            Some(former),
        );
        self.enter_new(qualname, Some(self.defs.len() - 1));
        self.visit(init);
        self.leave();
    }

    /// `load: () => { … }` in a literal that is given back (D87 (2)): named as a method written in the same place is (the containers of the
    /// literals around it are frames already). A def when its body does something (filter (c)) or the property carries a marker (D78); the scope
    /// opens either way. No former name: the naming rule before W1 had neither the def nor the frame.
    fn given_back_arrow(&mut self, n: RawNode, key: RawNode, init: RawNode) {
        let Some(text) = self.name_text(key) else {
            return;
        };
        let qualname = self.qualname_of(&text);
        let range = self.p.span(n);
        let marked = self
            .p
            .body(init)
            .is_some_and(|body| self.does_something(body))
            || self.has_marker(range.start);
        let index = marked.then(|| {
            self.add(
                Entry {
                    name: text,
                    kind: DefKind::Method,
                    is_function: true,
                    range,
                    name_range: self.p.span(key),
                    params: self.p.params(init),
                    node: self.p.span(init),
                },
                qualname.clone(),
                None,
            );
            self.defs.len() - 1
        });
        self.enter_new(qualname, index);
        self.visit(init);
        self.leave();
    }

    /// The name of the literal that the variable `name` holds, where its arrows are defs (D21).
    fn scope_of(&self, name: &str) -> Scope {
        Scope {
            name: self.qualname_of(name),
            former: self.former_of(name),
        }
    }

    /// `load: wrap(() => { … })` in an object literal (D76, D87 (1)): a method named under the literal when it has a `scope` (`api.load`), and as a
    /// method written in the same place is otherwise (`make.<locals>.load`).
    fn wrapped_property(
        &mut self,
        n: RawNode,
        key: RawNode,
        init: RawNode,
        wrapped: Wrapped,
        scope: Option<&Scope>,
    ) {
        let Some(text) = self.name_text(key) else {
            return;
        };
        let holder = Holder {
            qualname: match scope {
                Some(scope) => format!("{}.{text}", scope.name),
                None => self.qualname_of(&text),
            },
            name: text,
            kind: DefKind::Method,
            range: self.p.span(n),
            name_range: self.p.span(key),
        };
        self.hold(init, wrapped, holder);
    }

    /// The holder `holder` holds `init`. When `init` has the wrapping shape (D76, D79): open a `.<locals>.` scope named by the holder, with its
    /// function a def when it does something or the holder carries a marker (D78), walk `init` inside it, and say so. Otherwise change nothing.
    fn wrapped_holder(&mut self, init: RawNode, holder: Holder) -> bool {
        let Some(wrapped) = self.wrapped(init) else {
            return false;
        };
        self.hold(init, wrapped, holder);
        true
    }

    /// The holder `holder` holds `init`, which has the wrapping shape `wrapped`: see `wrapped_holder`.
    fn hold(&mut self, init: RawNode, wrapped: Wrapped, holder: Holder) {
        let marked = wrapped.does_something || self.has_marker(holder.range.start);
        let index = marked.then(|| {
            self.add(
                Entry {
                    name: holder.name,
                    kind: holder.kind,
                    is_function: true,
                    range: holder.range,
                    name_range: holder.name_range,
                    params: self.p.params(wrapped.function),
                    node: self.p.span(wrapped.function),
                },
                holder.qualname.clone(),
                None,
            );
            let index = self.defs.len() - 1;
            self.defs[index].wrappers = wrapped.wrappers;
            index
        });
        self.enter_new(holder.qualname, index);
        self.visit(init);
        self.leave();
    }

    /// Does the JSDoc block above byte `start` carry a marker of the outline's style? The reading `outline_with_nodes` gives a def afterwards.
    fn has_marker(&self, start: u32) -> bool {
        match self.style.placement {
            Placement::Docstring => {
                marker::marker_of(self.text, &self.p.above(start), self.style.label).is_some()
            }
            // a placement this analyzer does not build reads nothing
            _ => false,
        }
    }

    /// **The wrapping shape (D76, D88), the only place that decides what "wrapped" means**: `init`, the value a holder holds, is a call (under no
    /// `await`, `yield`, parentheses, `as` or `satisfies`). Two readings, the first that answers wins: the direct one (D76: among the direct
    /// arguments of the calls on the spine exactly one is an anonymous function) and the nested one (D88: an argument may also be a call that
    /// itself carries the function). See `read`. Answers with the innermost function, the wrapper texts outermost first, and filter (c).
    fn wrapped(&self, init: RawNode) -> Option<Wrapped> {
        let (function, wrappers) = self.read(init, false).or_else(|| self.read(init, true))?;
        let does_something = self
            .p
            .body(function)
            .is_some_and(|body| self.does_something(body));
        Some(Wrapped {
            function,
            wrappers,
            does_something,
        })
    }

    /// One reading of the call `init`. Going down its spine (a call of a call's result, a method called on a call's result) the last callee is a
    /// name or a chain of property accesses on a name that the file binds at its top level (filter (b)); and among the arguments of the calls on
    /// the spine exactly one **carries** the function, and it is the first argument of its call (filter (d)). An argument carries when it is an
    /// anonymous function, or, when `nest`, when it is a call that `read` itself answers for. Answers with the function and the callee texts of
    /// the carrying call at each level, outermost first.
    fn read(&self, init: RawNode, nest: bool) -> Option<(RawNode, Vec<String>)> {
        if self.p.kind(init) != NodeKind::CallExpression {
            return None;
        }
        // the calls on the spine: the function is carried by `call`'s argument number `at`, the inner texts are those of a nested carrier
        let mut found: Option<(RawNode, RawNode, usize, Vec<String>)> = None;
        let mut call = init;
        let last_callee = loop {
            for (at, argument) in self.p.arguments(call).into_iter().enumerate() {
                let carried = if self.is_function_value(argument) {
                    Some((argument, Vec::new()))
                } else if nest {
                    self.read(argument, true)
                } else {
                    None
                };
                if let Some((function, inner)) = carried {
                    if found.is_some() {
                        // two carriers name nothing
                        return None;
                    }
                    found = Some((function, call, at, inner));
                }
            }
            let callee = self.p.expression(call)?;
            match self.p.kind(callee) {
                NodeKind::CallExpression => call = callee,
                NodeKind::PropertyAccessExpression => match self.p.expression(callee) {
                    Some(object) if self.p.kind(object) == NodeKind::CallExpression => {
                        call = object;
                    }
                    _ => break callee,
                },
                _ => break callee,
            }
        };
        let (function, its_call, at, inner) = found?;
        // (d)
        if at != 0 {
            return None;
        }
        // the last callee is a name, or a chain of property accesses on a name; that name is bound at the top of the file (b)
        let mut first = last_callee;
        while self.p.kind(first) == NodeKind::PropertyAccessExpression {
            first = self.p.expression(first)?;
        }
        if self.p.kind(first) != NodeKind::Identifier {
            return None;
        }
        let first_text = self.p.slice(self.p.span(first))?;
        if self
            .top_level
            .binary_search_by(|n| n.as_str().cmp(first_text))
            .is_err()
        {
            return None;
        }
        let mut wrappers = vec![self.callee_text(self.p.expression(its_call)?)?];
        wrappers.extend(inner);
        Some((function, wrappers))
    }

    /// The text of a callee without any argument list or type argument list: an identifier is its text, a property access is
    /// `<object>.<name>`, a call is its callee's text. `None` for anything else (an element access, `this`, parentheses).
    fn callee_text(&self, n: RawNode) -> Option<String> {
        match self.p.kind(n) {
            NodeKind::Identifier => Some(self.p.slice(self.p.span(n))?.to_owned()),
            NodeKind::PropertyAccessExpression => {
                let object = self.callee_text(self.p.expression(n)?)?;
                let name = self.p.slice(self.p.span(self.p.name(n)?))?;
                Some(format!("{object}.{name}"))
            }
            NodeKind::CallExpression => self.callee_text(self.p.expression(n)?),
            _ => None,
        }
    }

    /// Filter (c): does `n`, a function's body, hold a call, a `new`, a JSX element, a tagged template, an `await` or a `yield`, at any depth
    /// (nested functions included)? Stops at the first.
    fn does_something(&self, n: RawNode) -> bool {
        matches!(
            self.p.kind(n),
            NodeKind::CallExpression
                | NodeKind::NewExpression
                | NodeKind::JsxElement
                | NodeKind::JsxSelfClosingElement
                | NodeKind::TaggedTemplateExpression
                | NodeKind::AwaitExpression
                | NodeKind::YieldExpression
        ) || self
            .p
            .children(n)
            .into_iter()
            .any(|child| self.does_something(child))
    }

    /// An arrow or a function expression with no name of its own: what a property can hold as a def. A named function expression is a def
    /// under its own name already, and a class expression is not a function.
    fn is_function_value(&self, n: RawNode) -> bool {
        matches!(
            self.p.kind(n),
            NodeKind::ArrowFunction | NodeKind::FunctionExpression
        ) && self.p.name(n).is_none()
    }

    /// A key that names a def: an identifier or a string literal. Not a computed key, a number or a private name.
    fn names_a_def(&self, key: RawNode) -> bool {
        matches!(
            self.p.kind(key),
            NodeKind::Identifier | NodeKind::StringLiteral
        )
    }

    /// The expression under `as T`, `as const`, `satisfies T`, `<T>x` and parentheses, however many.
    fn unwrapped(&self, mut n: RawNode) -> RawNode {
        while matches!(
            self.p.kind(n),
            NodeKind::AsExpression
                | NodeKind::SatisfiesExpression
                | NodeKind::TypeAssertion
                | NodeKind::ParenthesizedExpression
        ) {
            match self.p.expression(n) {
                Some(inner) => n = inner,
                None => break,
            }
        }
        n
    }

    /// An object literal under at least one wrapper.
    fn wraps_object_literal(&self, n: RawNode) -> bool {
        let inner = self.unwrapped(n);
        inner != n && self.p.kind(inner) == NodeKind::ObjectLiteral
    }

    /// A def with nothing to look inside: an enum, a type alias.
    fn leaf(&mut self, n: RawNode, kind: DefKind) {
        let Some((name, name_range)) = self.name_of(n) else {
            return;
        };
        self.enter(Entry {
            name,
            kind,
            is_function: false,
            range: self.p.span(n),
            name_range,
            params: Vec::new(),
            node: self.p.span(n),
        });
        self.leave();
    }

    /// An interface and its method signatures. Overload signatures have no implementation here, so each one is its own def with the same
    /// qualname (the core's `occurrence` tells them apart, as for duplicates in Python). Properties and call signatures are not defs.
    fn interface(&mut self, n: RawNode) {
        let Some((name, name_range)) = self.name_of(n) else {
            return;
        };
        self.enter(Entry {
            name,
            kind: DefKind::Interface,
            is_function: false,
            range: self.p.span(n),
            name_range,
            params: Vec::new(),
            node: self.p.span(n),
        });
        for m in self.p.members(n) {
            if self.p.kind(m) != NodeKind::MethodSignature {
                continue;
            }
            let Some((name, name_range)) = self.name_of(m) else {
                continue;
            };
            self.enter(Entry {
                name,
                kind: DefKind::Method,
                is_function: true,
                range: self.p.span(m),
                name_range,
                params: self.p.params(m),
                node: self.p.span(m),
            });
            self.leave();
        }
        self.leave();
    }

    /// `namespace N {}`, `module M {}`, `declare module "x" {}`, `declare global {}`. `namespace A.B {}` is two levels, `A` and `A.B`.
    /// A string name that is not an identifier keeps its quotes (`name_text`), so `"a/b".f` cannot be mistaken for a path.
    fn module(&mut self, n: RawNode) {
        let Some((name, name_range)) = self.name_of(n) else {
            return;
        };
        self.enter(Entry {
            name,
            kind: DefKind::Namespace,
            is_function: false,
            range: self.p.span(n),
            name_range,
            params: Vec::new(),
            node: self.p.span(n),
        });
        if let Some(body) = self.p.body(n) {
            self.visit(body);
        }
        self.leave();
    }
}

/// The spelling of a name, from the text of its node **as written**: `f`, `#secret`, `"my-key"`, `[Symbol.iterator]` (brackets included for a computed name,
/// spaces inside them as they are), `1`. One exception: a string that is a valid identifier loses its quotes, because `"load"() {}` and `load() {}` declare
/// the same member. Any other string keeps them, so `"a.b"` cannot be mistaken for a path.
///
/// The one rule for a name, which the outline and the analysis share, so that a member is spelled the same wherever it is named (rule 10): `K.[Symbol.iterator]`
/// in a class of the project and `Array.[Symbol.iterator]` in a library. It reads text only, so it cannot panic on any kind of name.
pub fn spell_name(written: &str) -> String {
    let inner = written
        .strip_prefix(['"', '\''])
        .and_then(|rest| rest.strip_suffix(['"', '\'']));
    match inner {
        Some(inner) if crate::sem::is_identifier_text(inner) => inner.to_owned(),
        _ => written.to_owned(),
    }
}
