//! The only file that imports the engine (`tsrs_*`). Everything else asks `Parsed` and gets plain data or a `RawNode`.
//!
//! tsrs keeps its tree in arenas and hands out `'static` pointers (`P<Node>`). The compiler cannot see when the arena is freed,
//! so a pointer must never outlive `with_parsed`. Two things keep that true: `RawNode`'s field is private to this file, and
//! `Parsed` is neither `Send` nor `Sync` and only lends itself to the closure.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::marker::PhantomData;

use analyzer_core::text::Span;
use tsrs_ast::{Kind, ModifierFlags, Node, NodeFlags, SourceFile, SourceFileParseOptions};
use tsrs_core::{LanguageVariant, P, ScriptKind, tspath};

use crate::Dialect;

/// First chunk of the region a parse lives in. Measured in S-TS2 (`ENGINE.md`): 64 KB held a 2,000-line file at 0.4 ms.
const CHUNK: usize = 64 * 1024;

/// A syntax node, valid only inside the `with_parsed` call that made it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct RawNode(P<Node>);

/// What the outline asks about a node. Everything else is `Other`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum NodeKind {
    SourceFile,
    FunctionDeclaration,
    FunctionExpression,
    ArrowFunction,
    ClassDeclaration,
    ClassExpression,
    MethodDeclaration,
    Constructor,
    GetAccessor,
    SetAccessor,
    PropertyDeclaration,
    ClassStaticBlock,
    VariableStatement,
    VariableDeclarationList,
    VariableDeclaration,
    ObjectLiteral,
    PropertyAssignment,
    /// `x as T` / `x as const`, `x satisfies T`, `<T>x`, `(x)`: they hold an expression and add nothing to it.
    AsExpression,
    SatisfiesExpression,
    TypeAssertion,
    ParenthesizedExpression,
    InterfaceDeclaration,
    MethodSignature,
    EnumDeclaration,
    TypeAliasDeclaration,
    ModuleDeclaration,
    ModuleBlock,
    ExportAssignment,
    Identifier,
    PrivateIdentifier,
    StringLiteral,
    NumericLiteral,
    ComputedPropertyName,
    /// `f(a)`: `expression` is the callee, `arguments` its arguments.
    CallExpression,
    /// `o.m`: `expression` is the object, `name` the member.
    PropertyAccessExpression,
    NewExpression,
    TaggedTemplateExpression,
    AwaitExpression,
    YieldExpression,
    JsxElement,
    JsxSelfClosingElement,
    ImportDeclaration,
    ImportEqualsDeclaration,
    Other,
}

/// The modifiers the outline reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Modifiers {
    pub(crate) export: bool,
    pub(crate) default: bool,
    pub(crate) declare: bool,
}

/// What kind of comment this is. A JSDoc block starts with `/**` (and is not the empty `/**/`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CommentKind {
    Line,
    Block,
    Jsdoc,
}

/// One comment: its bytes, from its first `/` to its last byte (a line comment stops before the line break).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Comment {
    pub(crate) span: Span,
    pub(crate) kind: CommentKind,
}

/// What stands above a token (a def's first byte): where the token starts, the comments before it in order, and whether those comments
/// open the file.
pub(crate) struct Above {
    pub(crate) start: u32,
    pub(crate) comments: Vec<Comment>,
    /// The token is the file's first: the comments above it begin at the top of the file.
    pub(crate) opens_file: bool,
}

/// A file parsed in a region. Lives only inside `with_parsed`.
pub(crate) struct Parsed<'a> {
    file: P<SourceFile>,
    text: &'a str,
    /// First byte of a token (a node's start) → where that node's leading trivia begins, for nodes that have any. Built on first use.
    trivia_start: OnceCell<HashMap<u32, u32>>,
    /// `*const ()` is neither `Send` nor `Sync`: a parse belongs to the thread (and region) that made it.
    _not_send: PhantomData<*const ()>,
}

fn script_kind(dialect: Dialect) -> ScriptKind {
    match dialect {
        Dialect::Ts => ScriptKind::TS,
        Dialect::Tsx => ScriptKind::TSX,
        Dialect::Js => ScriptKind::JS,
        Dialect::Jsx => ScriptKind::JSX,
    }
}

fn file_name(dialect: Dialect) -> &'static str {
    match dialect {
        Dialect::Ts => "/file.ts",
        Dialect::Tsx => "/file.tsx",
        Dialect::Js => "/file.js",
        Dialect::Jsx => "/file.jsx",
    }
}

/// Parse `text` in a region of its own, lend the tree to `f`, and free everything when `f` returns.
///
/// `R` should be owned data (`String`, `Vec`, `Outline`). A tsrs pointer inside `R` would dangle: the types cannot forbid it,
/// so only `RawNode` (whose field is private here) and the memory-loop test in `tests/` stand in the way.
pub(crate) fn with_parsed<R>(text: &str, dialect: Dialect, f: impl FnOnce(&Parsed<'_>) -> R) -> R {
    let region = tsrs_core::arena::Region::new_scratch(CHUNK);
    let _scope = region.enter();
    let name = file_name(dialect);
    let opts = SourceFileParseOptions {
        file_name: name.to_string(),
        path: tspath::to_path(name, "/", true),
        external_module_indicator_options: Default::default(),
    };
    // `_owned`, not `parse_source_file`: inside a region it clears the engine's global text-table slot when the region is freed
    // (ENGINE.md, S-TS2).
    let file = tsrs_parser::parse_source_file_owned(opts, text.to_string(), script_kind(dialect));
    f(&Parsed {
        file,
        text,
        trivia_start: OnceCell::new(),
        _not_send: PhantomData,
    })
}

fn map_kind(kind: Kind) -> NodeKind {
    match kind {
        Kind::SourceFile => NodeKind::SourceFile,
        Kind::FunctionDeclaration => NodeKind::FunctionDeclaration,
        Kind::FunctionExpression => NodeKind::FunctionExpression,
        Kind::ArrowFunction => NodeKind::ArrowFunction,
        Kind::ClassDeclaration => NodeKind::ClassDeclaration,
        Kind::ClassExpression => NodeKind::ClassExpression,
        Kind::MethodDeclaration => NodeKind::MethodDeclaration,
        Kind::Constructor => NodeKind::Constructor,
        Kind::GetAccessor => NodeKind::GetAccessor,
        Kind::SetAccessor => NodeKind::SetAccessor,
        Kind::PropertyDeclaration => NodeKind::PropertyDeclaration,
        Kind::ClassStaticBlockDeclaration => NodeKind::ClassStaticBlock,
        Kind::VariableStatement => NodeKind::VariableStatement,
        Kind::VariableDeclarationList => NodeKind::VariableDeclarationList,
        Kind::VariableDeclaration => NodeKind::VariableDeclaration,
        Kind::ObjectLiteralExpression => NodeKind::ObjectLiteral,
        Kind::PropertyAssignment => NodeKind::PropertyAssignment,
        Kind::AsExpression => NodeKind::AsExpression,
        Kind::SatisfiesExpression => NodeKind::SatisfiesExpression,
        Kind::TypeAssertionExpression => NodeKind::TypeAssertion,
        Kind::ParenthesizedExpression => NodeKind::ParenthesizedExpression,
        Kind::InterfaceDeclaration => NodeKind::InterfaceDeclaration,
        Kind::MethodSignature => NodeKind::MethodSignature,
        Kind::EnumDeclaration => NodeKind::EnumDeclaration,
        Kind::TypeAliasDeclaration => NodeKind::TypeAliasDeclaration,
        Kind::ModuleDeclaration => NodeKind::ModuleDeclaration,
        Kind::ModuleBlock => NodeKind::ModuleBlock,
        Kind::ExportAssignment => NodeKind::ExportAssignment,
        Kind::Identifier => NodeKind::Identifier,
        Kind::PrivateIdentifier => NodeKind::PrivateIdentifier,
        Kind::StringLiteral => NodeKind::StringLiteral,
        Kind::NumericLiteral => NodeKind::NumericLiteral,
        Kind::ComputedPropertyName => NodeKind::ComputedPropertyName,
        Kind::CallExpression => NodeKind::CallExpression,
        Kind::PropertyAccessExpression => NodeKind::PropertyAccessExpression,
        Kind::NewExpression => NodeKind::NewExpression,
        Kind::TaggedTemplateExpression => NodeKind::TaggedTemplateExpression,
        Kind::AwaitExpression => NodeKind::AwaitExpression,
        Kind::YieldExpression => NodeKind::YieldExpression,
        Kind::JsxElement => NodeKind::JsxElement,
        Kind::JsxSelfClosingElement => NodeKind::JsxSelfClosingElement,
        Kind::ImportDeclaration => NodeKind::ImportDeclaration,
        Kind::ImportEqualsDeclaration => NodeKind::ImportEqualsDeclaration,
        _ => NodeKind::Other,
    }
}

impl Parsed<'_> {
    pub(crate) fn root(&self) -> RawNode {
        RawNode(self.file.as_node())
    }

    pub(crate) fn kind(&self, n: RawNode) -> NodeKind {
        map_kind(n.0.kind())
    }

    /// The children of `n` in source order.
    pub(crate) fn children(&self, n: RawNode) -> Vec<RawNode> {
        let mut out = Vec::new();
        n.0.for_each_child(&mut |c| {
            out.push(RawNode(c));
            false
        });
        out
    }

    /// The name node of a declaration, when it has one.
    pub(crate) fn name(&self, n: RawNode) -> Option<RawNode> {
        n.0.name().map(RawNode)
    }

    pub(crate) fn initializer(&self, n: RawNode) -> Option<RawNode> {
        n.0.initializer().map(RawNode)
    }

    /// The expression a node holds: of an `export default …` / `export = …`, the callee of a call (`f` in `f(a)`, which can itself be a
    /// call), and the object of a property access (`a.b` in `a.b.c`).
    pub(crate) fn expression(&self, n: RawNode) -> Option<RawNode> {
        n.0.expression().map(RawNode)
    }

    /// The arguments of a call or a `new`, in source order. Empty for any other kind, and for `new C` with no list.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "read by the wrapped rule, W1 commit 4")
    )]
    pub(crate) fn arguments(&self, call: RawNode) -> Vec<RawNode> {
        match self.kind(call) {
            NodeKind::CallExpression | NodeKind::NewExpression => {
                call.0.arguments().iter().copied().map(RawNode).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The names the file binds at its top level, sorted, without duplicates: what an import brings in (the local name), an
    /// `import e = …`, a function, class, enum or namespace with an identifier name, and every name a `var` / `let` / `const` declares,
    /// through binding patterns. Nothing inside a function, class, block or namespace; no re-export.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "read by the wrapped rule, W1 commit 4")
    )]
    pub(crate) fn top_level_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for statement in self.statements(self.root()) {
            let n = statement.0;
            match n.kind() {
                Kind::ImportDeclaration => {
                    if let Some(clause) = n.import_clause() {
                        self.push_name(clause.name(), &mut names);
                        match clause.as_import_clause().named_bindings() {
                            Some(b) if b.kind() == Kind::NamespaceImport => {
                                self.push_name(b.name(), &mut names)
                            }
                            Some(b) => {
                                for specifier in b.elements() {
                                    self.push_name(specifier.name(), &mut names);
                                }
                            }
                            None => {}
                        }
                    }
                }
                Kind::ImportEqualsDeclaration
                | Kind::FunctionDeclaration
                | Kind::ClassDeclaration
                | Kind::EnumDeclaration
                | Kind::ModuleDeclaration => self.push_name(n.name(), &mut names),
                Kind::VariableStatement => {
                    for declaration in self.declarations(statement) {
                        self.push_name(declaration.0.name(), &mut names);
                    }
                }
                _ => {}
            }
        }
        names.sort();
        names.dedup();
        names
    }

    /// The names a binding name introduces: an identifier is one; a binding pattern is the names of its elements (not the property keys).
    /// Anything else (a string-literal module name, an omitted element) adds none.
    fn push_name(&self, name: Option<P<Node>>, out: &mut Vec<String>) {
        let Some(name) = name else { return };
        match name.kind() {
            Kind::Identifier => {
                if let Some(written) = self.slice(self.span(RawNode(name))) {
                    out.push(written.to_owned());
                }
            }
            Kind::ObjectBindingPattern | Kind::ArrayBindingPattern => {
                for element in name.elements() {
                    if element.kind() == Kind::BindingElement {
                        self.push_name(element.name(), out);
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn body(&self, n: RawNode) -> Option<RawNode> {
        n.0.body().map(RawNode)
    }

    /// The members of a class, interface, enum or object literal, in source order.
    pub(crate) fn members(&self, n: RawNode) -> Vec<RawNode> {
        match self.kind(n) {
            NodeKind::ObjectLiteral => n.0.properties().iter().copied().map(RawNode).collect(),
            _ => n.0.members().iter().copied().map(RawNode).collect(),
        }
    }

    /// The statements of a source file, block or module block. Other kinds have none.
    pub(crate) fn statements(&self, n: RawNode) -> Vec<RawNode> {
        if n.0.can_have_statements() {
            n.0.statements().iter().copied().map(RawNode).collect()
        } else {
            Vec::new()
        }
    }

    /// The declarations of a `VariableStatement`, in source order.
    pub(crate) fn declarations(&self, n: RawNode) -> Vec<RawNode> {
        let list = match self.kind(n) {
            NodeKind::VariableStatement => n.0.as_variable_statement().declaration_list(),
            NodeKind::VariableDeclarationList => n.0,
            _ => return Vec::new(),
        };
        list.as_variable_declaration_list()
            .declarations()
            .nodes()
            .iter()
            .copied()
            .map(RawNode)
            .collect()
    }

    /// `const` on a `VariableDeclaration` (the engine's rule accepts only `const`: a `let` can be reassigned).
    pub(crate) fn is_const(&self, declaration: RawNode) -> bool {
        tsrs_ast::get_combined_node_flags(declaration.0).intersects(NodeFlags::Const)
    }

    pub(crate) fn modifiers(&self, n: RawNode) -> Modifiers {
        let flags = n.0.modifier_flags();
        Modifiers {
            export: flags.intersects(ModifierFlags::Export),
            default: flags.intersects(ModifierFlags::Default),
            declare: flags.intersects(ModifierFlags::Ambient),
        }
    }

    /// The `default` keyword of `export default …`, for a def that has no name token to point at.
    pub(crate) fn default_keyword(&self, n: RawNode) -> Option<Span> {
        n.0.modifier_nodes()
            .iter()
            .find(|m| m.kind() == Kind::DefaultKeyword)
            .map(|&m| self.span(RawNode(m)))
    }

    /// The parameter names of a function-like node, as written, on one line: `a`, `{ x, y }`, `[h, ...t]`. A rest parameter's `...` is not part of it.
    pub(crate) fn params(&self, n: RawNode) -> Vec<String> {
        n.0.parameters()
            .iter()
            .filter_map(|p| p.name())
            .filter_map(|name| self.slice(self.span(RawNode(name))))
            // a destructuring pattern can span lines: one line, single spaces
            .map(|written| written.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect()
    }

    /// The node's own bytes: from its first token (a decorator, a modifier, a keyword) to its end. Leading comments are not in it:
    /// tsrs's `pos` includes all leading trivia, so the start is moved past it.
    pub(crate) fn span(&self, n: RawNode) -> Span {
        let end = n.0.end().source_offset().unwrap_or(0);
        let pos = n.0.pos().source_offset().unwrap_or(0);
        let start = tsrs_scanner::skip_trivia(self.text, pos).min(end);
        Span::new(start, end)
    }

    /// The text a span covers; `None` if it is out of bounds or cuts a character.
    pub(crate) fn slice(&self, span: Span) -> Option<&str> {
        span.slice(self.text)
    }

    /// The comments directly before the token that starts at byte `start` (a def's first byte), in order. Comments on the previous token's
    /// own line are not among them: they trail that token.
    pub(crate) fn comments_before(&self, start: u32) -> Vec<Comment> {
        let index = self.trivia_start.get_or_init(|| self.index_trivia());
        match index.get(&start) {
            Some(&from) => self.comments_from(from),
            None => Vec::new(),
        }
    }

    /// What stands above the token that starts at byte `start`.
    pub(crate) fn above(&self, start: u32) -> Above {
        Above {
            start,
            comments: self.comments_before(start),
            opens_file: self.token_after(0) == start,
        }
    }

    /// The comments from byte `from` up to the next token, in order. With `from == 0` this is the top of the file.
    pub(crate) fn comments_from(&self, from: u32) -> Vec<Comment> {
        // the engine's range type needs the file's own `'static` copy of the text; offsets are the same
        let text = self.file.text();
        tsrs_scanner::get_leading_comment_ranges(text, from)
            .map(|c| {
                let span = Span::new(c.pos(), c.end());
                let written = span.slice(text).unwrap_or("");
                let kind = if c.kind == Kind::SingleLineCommentTrivia {
                    CommentKind::Line
                } else if written.starts_with("/**") && written != "/**/" {
                    CommentKind::Jsdoc
                } else {
                    CommentKind::Block
                };
                Comment { span, kind }
            })
            .collect()
    }

    /// The first line of the file when it is a `#!` line, without its line break; empty when there is none.
    pub(crate) fn shebang(&self) -> &str {
        tsrs_scanner::get_shebang(self.text)
    }

    /// The first byte of the first token at or after `from`: past blanks and comments.
    pub(crate) fn token_after(&self, from: u32) -> u32 {
        tsrs_scanner::skip_trivia(self.text, from)
    }

    /// One pass over the tree: for every node that has leading trivia, where its token starts and where the trivia begins. The first
    /// node (the outermost) found for a start wins: a statement, not its first child.
    fn index_trivia(&self) -> HashMap<u32, u32> {
        let mut index = HashMap::new();
        let mut todo = vec![self.root()];
        while let Some(n) = todo.pop() {
            let pos = n.0.pos().source_offset().unwrap_or(0);
            let start = self.span(n).start;
            if start != pos {
                index.entry(start).or_insert(pos);
            }
            // pushed in reverse so that children come off in source order: a pre-order walk, without recursion
            todo.extend(self.children(n).into_iter().rev());
        }
        index
    }

    /// The parse errors, in the order the engine reports them: a range and an English message. (`message_text()` is empty for
    /// ordinary diagnostics; `localize()` builds the text from the message and its arguments.)
    pub(crate) fn syntax_errors(&self) -> Vec<(Span, String)> {
        let len = u32::try_from(self.text.len()).unwrap_or(u32::MAX);
        self.file
            .diagnostics()
            .iter()
            .map(|d| {
                let start = d.pos().unwrap_or(0).min(len);
                let end = start.saturating_add(d.len().unwrap_or(0)).min(len);
                (Span::new(start, end), d.localize())
            })
            .collect()
    }
}

/// Is `text` an identifier as the engine scans one (`foo`, `$x`, `café`)? A reserved word is one too: `class` is a valid member name. `my-key`, `1a`, a text with an
/// escape in it and the empty text are not.
pub(crate) fn is_identifier_text(text: &str) -> bool {
    !text.is_empty() && tsrs_scanner::is_identifier_text(text, LanguageVariant::Standard)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str, dialect: Dialect) -> Vec<NodeKind> {
        with_parsed(text, dialect, |p| {
            p.statements(p.root())
                .into_iter()
                .map(|n| p.kind(n))
                .collect()
        })
    }

    #[test]
    fn every_dialect_parses() {
        let ts = "function f(a: number): number { return a; }\nclass C { m() {} }\n";
        let js = "function f(a) { return a; }\nclass C { m() {} }\n";
        for (text, dialect) in [
            (ts, Dialect::Ts),
            (ts, Dialect::Tsx),
            (js, Dialect::Js),
            (js, Dialect::Jsx),
        ] {
            assert_eq!(
                kinds(text, dialect),
                [NodeKind::FunctionDeclaration, NodeKind::ClassDeclaration],
                "{dialect:?}"
            );
            with_parsed(text, dialect, |p| {
                assert!(p.syntax_errors().is_empty(), "{dialect:?}")
            });
        }
    }

    #[test]
    fn the_dialect_changes_how_angle_brackets_parse() {
        let text = "const x = <T>y;\n";
        let errors = |dialect| with_parsed(text, dialect, |p| p.syntax_errors().len());
        assert_eq!(errors(Dialect::Ts), 0, "a cast in .ts");
        assert!(errors(Dialect::Tsx) > 0, "the start of an element in .tsx");
    }

    #[test]
    fn jsx_parses_in_jsx_and_tsx_only() {
        let text = "const e = <div>hi</div>;\n";
        let errors = |dialect| with_parsed(text, dialect, |p| p.syntax_errors().len());
        assert_eq!(errors(Dialect::Tsx), 0);
        assert_eq!(errors(Dialect::Jsx), 0);
        assert!(errors(Dialect::Ts) > 0);
    }

    #[test]
    fn a_node_starts_at_its_first_token_not_at_the_comment_above() {
        let text = "// licence\n/** doc */\n@dec\nexport class C {}\n";
        with_parsed(text, Dialect::Ts, |p| {
            let class = p.statements(p.root())[0];
            let span = p.span(class);
            assert_eq!(p.slice(span), Some("@dec\nexport class C {}"));
        });
    }

    #[test]
    fn names_params_modifiers_and_body() {
        let text = "export default async function go(a, { b, c }, ...rest) {}\n";
        with_parsed(text, Dialect::Js, |p| {
            let f = p.statements(p.root())[0];
            let name = p.name(f).and_then(|n| p.slice(p.span(n)));
            assert_eq!(name, Some("go"));
            assert_eq!(p.params(f), ["a", "{ b, c }", "rest"]);
            let m = p.modifiers(f);
            assert!(m.export && m.default && !m.declare);
            assert!(p.body(f).is_some());
        });
    }

    #[test]
    fn const_and_let_are_told_apart() {
        with_parsed("const a = 1;\nlet b = 2;\nvar c = 3;\n", Dialect::Js, |p| {
            let flags: Vec<bool> = p
                .statements(p.root())
                .into_iter()
                .flat_map(|s| p.declarations(s))
                .map(|d| p.is_const(d))
                .collect();
            assert_eq!(flags, [true, false, false]);
        });
    }

    #[test]
    fn a_syntax_error_is_reported_with_a_range_inside_the_text() {
        let text = "function f( {\n";
        with_parsed(text, Dialect::Ts, |p| {
            let errors = p.syntax_errors();
            assert!(!errors.is_empty());
            assert!(
                errors
                    .iter()
                    .all(|(s, m)| s.end as usize <= text.len() && !m.is_empty())
            );
        });
    }

    /// Every node under `n`, `n` first, in source order.
    fn all_nodes(p: &Parsed<'_>, n: RawNode) -> Vec<RawNode> {
        let mut out = vec![n];
        for c in p.children(n) {
            out.extend(all_nodes(p, c));
        }
        out
    }

    fn text_of<'p>(p: &'p Parsed<'_>, n: RawNode) -> &'p str {
        p.slice(p.span(n)).unwrap()
    }

    #[test]
    fn the_new_kinds_are_told_apart() {
        let text = "f(a);\no.m;\nnew C();\ntag`x`;\nasync function af() { await p; }\n\
                    function* g() { yield v; }\n<A></A>;\n<B />;\nimport d from \"m\";\nimport e = require(\"e\");\n";
        with_parsed(text, Dialect::Tsx, |p| {
            let nodes = all_nodes(p, p.root());
            // a node and its only child can span the same bytes (`f(a);` and `f(a)`): collect every kind written that way
            let kind_of = |written: &str| -> Vec<NodeKind> {
                nodes
                    .iter()
                    .filter(|&&n| text_of(p, n) == written)
                    .map(|&n| p.kind(n))
                    .collect()
            };
            let expect = [
                ("f(a)", NodeKind::CallExpression),
                ("o.m", NodeKind::PropertyAccessExpression),
                ("new C()", NodeKind::NewExpression),
                ("tag`x`", NodeKind::TaggedTemplateExpression),
                ("await p", NodeKind::AwaitExpression),
                ("yield v", NodeKind::YieldExpression),
                ("<A></A>", NodeKind::JsxElement),
                ("<B />", NodeKind::JsxSelfClosingElement),
                ("import d from \"m\";", NodeKind::ImportDeclaration),
                (
                    "import e = require(\"e\");",
                    NodeKind::ImportEqualsDeclaration,
                ),
            ];
            for (written, kind) in expect {
                assert!(
                    kind_of(written).contains(&kind),
                    "{written}: {:?}",
                    kind_of(written)
                );
            }
        });
    }

    #[test]
    fn arguments_and_callee_of_a_curried_call() {
        let text = "const x = f(a, () => 1)(b);\n";
        with_parsed(text, Dialect::Ts, |p| {
            let declaration = p.declarations(p.statements(p.root())[0])[0];
            let outer = p.initializer(declaration).unwrap();
            assert_eq!(p.kind(outer), NodeKind::CallExpression);
            let texts = |nodes: Vec<RawNode>| -> Vec<&str> {
                nodes.into_iter().map(|n| text_of(p, n)).collect()
            };
            assert_eq!(texts(p.arguments(outer)), ["b"]);
            let inner = p.expression(outer).unwrap();
            assert_eq!(p.kind(inner), NodeKind::CallExpression);
            assert_eq!(texts(p.arguments(inner)), ["a", "() => 1"]);
            let callee = p.expression(inner).unwrap();
            assert_eq!(text_of(p, callee), "f");
            assert!(p.arguments(callee).is_empty(), "an identifier has none");
            assert!(p.arguments(declaration).is_empty(), "nor a declaration");
        });
    }

    #[test]
    fn new_without_a_list_has_no_arguments() {
        with_parsed("new C;\nnew D(1, 2);\n", Dialect::Ts, |p| {
            let news: Vec<RawNode> = all_nodes(p, p.root())
                .into_iter()
                .filter(|&n| p.kind(n) == NodeKind::NewExpression)
                .collect();
            assert_eq!(news.len(), 2);
            assert!(p.arguments(news[0]).is_empty());
            assert_eq!(p.arguments(news[1]).len(), 2);
        });
    }

    #[test]
    fn a_member_call() {
        with_parsed("a.b.c(x);\n", Dialect::Ts, |p| {
            let call = all_nodes(p, p.root())
                .into_iter()
                .find(|&n| p.kind(n) == NodeKind::CallExpression)
                .unwrap();
            let callee = p.expression(call).unwrap();
            assert_eq!(p.kind(callee), NodeKind::PropertyAccessExpression);
            assert_eq!(text_of(p, p.expression(callee).unwrap()), "a.b");
            assert_eq!(text_of(p, p.name(callee).unwrap()), "c");
        });
    }

    #[test]
    fn top_level_names_of_a_module() {
        let text = concat!(
            "import d, { a, b as c } from \"m\"; import * as ns from \"n\"; import type { T } from \"t\"; import e = require(\"e\"); function f() {}",
            " class K {} enum E { X } namespace N {} declare function g(): void; const { h, i: [j, ...k], ...l } = o; let m = 1; export const n = 2;",
            " export default function q() {} function outer() { const inner = 1; } export { z } from \"z\";",
        );
        with_parsed(text, Dialect::Ts, |p| {
            assert_eq!(
                p.top_level_names(),
                [
                    "E", "K", "N", "T", "a", "c", "d", "e", "f", "g", "h", "j", "k", "l", "m", "n",
                    "ns", "outer", "q"
                ]
            );
        });
    }

    #[test]
    fn top_level_names_of_commonjs() {
        with_parsed(
            "const { wrap } = require(\"lib\"); const t = 1;\n",
            Dialect::Js,
            |p| assert_eq!(p.top_level_names(), ["t", "wrap"]),
        );
    }

    #[test]
    fn many_parses_in_a_row_work() {
        for i in 0..200 {
            let text = format!("function f{i}() {{}}\n");
            assert_eq!(kinds(&text, Dialect::Ts), [NodeKind::FunctionDeclaration]);
        }
    }
}
