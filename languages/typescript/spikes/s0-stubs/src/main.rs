//! S0 spikes of the stubs plan (docs/03-typescript/14-stubs/04-s0-measure-and-spikes.md §3, §4). Throwaway.
//!
//! usage:
//!   s0-stubs census <dir> [--out <file>]
//!   s0-stubs resolve <dir> <list>

mod ground;
mod keys;
mod members;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tsrs_ast::{Kind, ModifierFlags, Node, Symbol, SymbolFlags};
use tsrs_checker::{Checker, SignatureKind, TypeFlags};
use tsrs_compiler::{Context, Program, ProgramOptions, ProgramRegions};
use tsrs_core::arena::Region;
use tsrs_core::{CompilerOptions, P, RESOLUTION_MODE_ESM};
use tsrs_module::{ResolutionHost, ResolverOptions};
use tsrs_tsoptions::ParseConfigHost;
use tsrs_vfs::{FS, bundled, cachedvfs, osvfs};

const BUNDLED: &str = "typescript:lib";

struct ConfigHost {
    fs: Arc<dyn FS>,
    cwd: String,
}

impl ParseConfigHost for ConfigHost {
    fn fs(&self) -> &dyn FS {
        &*self.fs
    }
    fn get_current_directory(&self) -> &str {
        &self.cwd
    }
}

impl ResolutionHost for ConfigHost {
    fn fs(&self) -> &dyn FS {
        &*self.fs
    }
    fn get_current_directory(&self) -> &str {
        &self.cwd
    }
}

// ---------------------------------------------------------------------------------------------------- text helpers

fn line_of(text: &str, offset: usize) -> usize {
    1 + text.as_bytes()[..offset.min(text.len())]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
}

fn start_of(text: &str, node: P<Node>) -> usize {
    let pos = node.pos().source_offset().unwrap_or(0);
    tsrs_scanner::skip_trivia(text, pos) as usize
}

fn text_of(text: &str, node: P<Node>) -> String {
    let start = start_of(text, node);
    let end = node.end().source_offset().map_or(start, |e| e as usize);
    text.get(start..end).unwrap_or("?").to_string()
}

fn squash(s: &str, max: usize) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > max {
        format!("{}…", one.chars().take(max).collect::<String>())
    } else {
        one
    }
}

fn for_each_node(node: P<Node>, f: &mut dyn FnMut(P<Node>)) {
    f(node);
    node.for_each_child(&mut |c| {
        for_each_node(c, f);
        false
    });
}

fn file_of(node: P<Node>) -> P<tsrs_ast::SourceFile> {
    tsrs_ast::get_source_file_of_node(node).expect("a node has a file")
}

/// `file:line` with the file as the project spells it, relative to `root`.
fn site_of(root: &str, node: P<Node>) -> String {
    let file = file_of(node);
    let text = file.text();
    let name = file.file_name();
    let rel = name
        .strip_prefix(root)
        .map_or(name, |r| r.trim_start_matches('/'));
    format!("{rel}:{}", line_of(text, start_of(text, node)))
}

// ---------------------------------------------------------------------------------------------------- where a file is

fn package_in_node_modules(path: &str) -> Option<String> {
    let (_, inside) = path.rsplit_once("/node_modules/")?;
    let mut parts = inside.split('/');
    let first = parts.next().filter(|p| !p.is_empty())?;
    if !first.starts_with('@') {
        return Some(first.to_owned());
    }
    let name = parts.next().filter(|p| !p.is_empty())?;
    if first == "@types" {
        return Some(match name.split_once("__") {
            Some((scope, name)) => format!("@{scope}/{name}"),
            None => name.to_owned(),
        });
    }
    Some(format!("{first}/{name}"))
}

/// The path of a declaration file inside its package: what follows `node_modules/<package>/`.
fn file_in_package(path: &str) -> String {
    match path.rsplit_once("/node_modules/") {
        Some((_, inside)) => {
            let mut parts = inside.split('/');
            let first = parts.next().unwrap_or("");
            if first.starts_with('@') {
                parts.next();
            }
            parts.collect::<Vec<_>>().join("/")
        }
        None => path.rsplit('/').next().unwrap_or(path).to_string(),
    }
}

/// The package a file belongs to when it is outside the project: a bundled library or a file under `node_modules`.
fn package_of(program: &Program, file: P<tsrs_ast::SourceFile>) -> Option<String> {
    if program.is_source_file_default_library(file.path()) {
        return Some(BUNDLED.into());
    }
    package_in_node_modules(file.file_name())
}

fn is_test_path(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.contains(".test.")
        || name.contains(".spec.")
        || name.contains(".bench.")
        || path
            .split('/')
            .any(|c| c == "test" || c == "tests" || c == "__tests__")
}

fn is_project_census_file(program: &Program, file: P<tsrs_ast::SourceFile>) -> bool {
    let name = file.file_name();
    !(name.contains("/node_modules/")
        || program.is_source_file_default_library(file.path())
        || name.starts_with("bundled:")
        || name.ends_with(".d.ts")
        || name.ends_with(".d.mts")
        || name.ends_with(".d.cts")
        || is_test_path(name))
}

// ---------------------------------------------------------------------------------------------------- the climb

fn is_signature_like(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::FunctionDeclaration
            | Kind::FunctionExpression
            | Kind::ArrowFunction
            | Kind::MethodDeclaration
            | Kind::MethodSignature
            | Kind::CallSignature
            | Kind::ConstructSignature
            | Kind::FunctionType
            | Kind::ConstructorType
            | Kind::Constructor
            | Kind::GetAccessor
            | Kind::SetAccessor
    )
}

/// Kinds the climb stops at: where the exported thing is named.
fn is_terminal(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::VariableDeclaration
            | Kind::FunctionDeclaration
            | Kind::MethodSignature
            | Kind::PropertySignature
            | Kind::MethodDeclaration
            | Kind::PropertyDeclaration
            | Kind::Constructor
            | Kind::ClassDeclaration
            | Kind::TypeAliasDeclaration
            | Kind::InterfaceDeclaration
            | Kind::GetAccessor
            | Kind::SetAccessor
    )
}

#[derive(Clone)]
struct Climbed {
    /// the node the climb stopped at
    terminal: P<Node>,
    /// dotted name: namespaces, interfaces and classes around it, outermost first, then its own name
    name: String,
    depth: u32,
}

fn name_text(node: P<Node>) -> Option<String> {
    let n = node.name()?;
    match n.kind() {
        Kind::Identifier | Kind::StringLiteral | Kind::NumericLiteral | Kind::PrivateIdentifier => {
            Some(n.text().to_string())
        }
        Kind::ComputedPropertyName => {
            let file = file_of(node);
            Some(squash(&text_of(file.text(), n), 40))
        }
        _ => None,
    }
}

/// Climb from a signature's declaration to the exported declaration it belongs to, counting the signatures it is the return type of.
fn climb(decl: P<Node>) -> Option<Climbed> {
    let mut cur = decl;
    let mut depth = 0u32;
    // a type is "the return type of" a parent signature when the parent's type node is it (through type literals and parentheses)
    let mut via: P<Node> = decl;
    let terminal = loop {
        if is_terminal(cur.kind()) {
            break cur;
        }
        let parent = cur.parent()?;
        match parent.kind() {
            Kind::TypeLiteral
            | Kind::ParenthesizedType
            | Kind::IntersectionType
            | Kind::UnionType => {
                // climbed through; if the literal is a return type, the next signature-like parent counts it
                via = parent;
                cur = parent;
                continue;
            }
            k if is_signature_like(k) => {
                if parent.type_node() == Some(via) || parent.type_node() == Some(cur) {
                    depth += 1;
                }
                via = parent;
                cur = parent;
            }
            _ => {
                // anything else (a property signature, a variable declaration, an alias) is a terminal or a dead end
                if is_terminal(parent.kind()) {
                    via = cur;
                    cur = parent;
                } else {
                    return None;
                }
            }
        }
    };
    let mut parts: Vec<String> = Vec::new();
    // the terminal's own name: a default export is named `default`
    let own = if terminal.modifier_flags().intersects(ModifierFlags::Default)
        && matches!(
            terminal.kind(),
            Kind::FunctionDeclaration | Kind::ClassDeclaration
        ) {
        Some("default".to_string())
    } else {
        name_text(terminal)
    };
    parts.push(own?);
    let mut up = terminal.parent();
    while let Some(p) = up {
        match p.kind() {
            Kind::InterfaceDeclaration | Kind::ClassDeclaration | Kind::ModuleDeclaration => {
                if let Some(n) = name_text(p)
                    && p.name().is_some_and(|x| x.kind() == Kind::Identifier)
                {
                    parts.push(n);
                }
            }
            Kind::SourceFile => break,
            _ => {}
        }
        up = p.parent();
    }
    parts.reverse();
    Some(Climbed {
        terminal,
        name: parts.join("."),
        depth,
    })
}

// ---------------------------------------------------------------------------------------------------- the class rule

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Class {
    One,
    Two,
    R,
    Three,
}

impl Class {
    fn label(self) -> &'static str {
        match self {
            Class::One => "1",
            Class::Two => "2",
            Class::R => "R",
            Class::Three => "3",
        }
    }
}

fn class_of(checker: &mut Checker, decl: P<Node>) -> Class {
    if !is_signature_like(decl.kind()) {
        return Class::Three;
    }
    let sig = checker.get_signature_from_declaration_exported(decl);
    let params = sig.parameters();
    let Some(&first) = params.first() else {
        return Class::Three;
    };
    let ret = checker.get_return_type_of_signature_exported(sig);
    let param = checker.get_type_of_symbol_exported(first);
    if param.flags().intersects(TypeFlags::TypeParameter) && param == ret {
        return Class::One;
    }
    let ps = checker.get_signatures_of_type_exported(param, SignatureKind::Call);
    let rs = checker.get_signatures_of_type_exported(ret, SignatureKind::Call);
    if ps.len() == 1 && rs.len() == 1 {
        let (pp, rp) = (ps[0].parameters(), rs[0].parameters());
        let same = !pp.is_empty()
            && pp.len() == rp.len()
            && pp.iter().zip(rp.iter()).all(|(&a, &b)| {
                let (ta, tb) = (
                    checker.get_type_of_symbol_exported(a),
                    checker.get_type_of_symbol_exported(b),
                );
                ta == tb
            });
        if same {
            return Class::Two;
        }
    }
    if ps.len() == 1 {
        let pr = checker.get_return_type_of_signature_exported(ps[0]);
        if pr.flags().intersects(TypeFlags::TypeParameter) && pr == ret {
            return Class::R;
        }
    }
    Class::Three
}

// ---------------------------------------------------------------------------------------------------- flags at a site

const FLAGS: [char; 8] = ['F', 'N', 'O', 'H', 'C', 'M', 'Y', 'P'];

fn through(mut node: P<Node>) -> P<Node> {
    while let Some(p) = node.parent() {
        match p.kind() {
            Kind::ParenthesizedExpression
            | Kind::AwaitExpression
            | Kind::YieldExpression
            | Kind::AsExpression
            | Kind::SatisfiesExpression
            | Kind::NonNullExpression
            | Kind::TypeAssertionExpression => node = p,
            _ => break,
        }
    }
    node
}

fn is_function_in_place(n: P<Node>) -> bool {
    matches!(n.kind(), Kind::ArrowFunction | Kind::FunctionExpression)
}

fn arguments_of(site: P<Node>) -> Vec<P<Node>> {
    match site.kind() {
        Kind::CallExpression | Kind::NewExpression => site.arguments().to_vec(),
        _ => Vec::new(),
    }
}

fn names_project_declaration(checker: &mut Checker, program: &Program, ident: P<Node>) -> bool {
    let Some(mut sym) = checker.get_symbol_at_location_exported(ident) else {
        return false;
    };
    if sym.flags().intersects(SymbolFlags::Alias) {
        sym = checker.get_aliased_symbol(sym);
    }
    sym.declarations().iter().any(|d| {
        let f = file_of(*d);
        matches!(
            d.kind(),
            Kind::FunctionDeclaration | Kind::ClassDeclaration | Kind::VariableDeclaration
        ) && package_of(program, f).is_none()
    })
}

fn flags_at(checker: &mut Checker, program: &Program, site: P<Node>) -> [bool; 8] {
    let mut f = [false; 8];
    let text = file_of(site).text();
    for a in arguments_of(site) {
        if is_function_in_place(a) {
            f[0] = true;
        }
        if a.kind() == Kind::Identifier && names_project_declaration(checker, program, a) {
            f[1] = true;
        }
        if a.kind() == Kind::ObjectLiteralExpression {
            f[2] = true;
        }
    }
    let top = through(site);
    if let Some(p) = top.parent() {
        let is_init = match p.kind() {
            Kind::VariableDeclaration => p.initializer() == Some(top),
            Kind::PropertyAssignment => p.initializer() == Some(top),
            _ => false,
        };
        f[3] = is_init;
    }
    if let Some(p) = site.parent() {
        match p.kind() {
            Kind::CallExpression | Kind::NewExpression => {
                if p.expression() == Some(site) {
                    f[4] = true;
                } else if p.arguments().contains(&site) {
                    f[7] = true;
                }
            }
            Kind::PropertyAccessExpression | Kind::ElementAccessExpression => {
                if p.expression() == Some(site) {
                    f[5] = true;
                }
            }
            Kind::AwaitExpression => f[6] = true,
            Kind::YieldExpression => {
                let t = text_of(text, p);
                if t.trim_start()
                    .trim_start_matches("yield")
                    .trim_start()
                    .starts_with('*')
                {
                    f[6] = true;
                }
            }
            _ => {}
        }
    }
    f
}

// ---------------------------------------------------------------------------------------------------- loading

fn with_program<R>(dir: &str, f: impl FnOnce(&str, &Program, &mut Checker, &ConfigHost) -> R) -> R {
    let dir = std::fs::canonicalize(dir).expect("directory");
    let cwd = dir.to_string_lossy().to_string();
    let fs: Arc<dyn FS> = Arc::new(bundled::wrap_fs(cachedvfs::from(osvfs::fs())));
    let host = ConfigHost {
        fs: Arc::clone(&fs),
        cwd: cwd.clone(),
    };
    let region = Region::new_scratch(1 << 20);
    let _scope = region.enter();
    let loaders = Arc::new(ProgramRegions::default());
    let t_load = Instant::now();
    let (config, diagnostics) = tsrs_tsoptions::get_parsed_command_line_of_config_file(
        &format!("{cwd}/tsconfig.json"),
        None,
        None,
        &host,
        None,
    );
    for d in diagnostics.iter().take(3) {
        eprintln!("config diagnostic: {}", d.localize());
    }
    let mut config = config.expect("config");
    let options = config
        .compiler_options()
        .map(|o| (*o).clone())
        .unwrap_or_default();
    config.parsed_config.compiler_options = Some(P::new(CompilerOptions {
        checkers: Some(1),
        ..options
    }));
    let compiler_host =
        tsrs_compiler::new_compiler_host(&cwd, fs, &bundled::default_lib_path(), None, None, None);
    let mut options = ProgramOptions::new(P::new(config), compiler_host);
    options.checker_regions = true;
    options.regions = Some(Arc::clone(&loaders));
    let program = tsrs_compiler::new_program(options);
    program.bind_source_files();
    eprintln!(
        "load + bind: {:?}, files: {}",
        t_load.elapsed(),
        program.get_source_files().len()
    );
    let mut checker = program.get_type_checker(&Context::default());
    f(&cwd, &program, &mut checker, &host)
}

// ---------------------------------------------------------------------------------------------------- one site

struct Site {
    node: P<Node>,
    /// the declaration of the resolved signature
    decl: P<Node>,
    site: String,
    callee: String,
    package: String,
    file: String,
    name: String,
    depth: u32,
    class: Class,
    flags: [bool; 8],
    terminal: P<Node>,
    /// calls in the callee's spine: `f(a)(b)` is 1
    syn_depth: u32,
    /// the declaration of the innermost call of the spine
    base_decl: Option<P<Node>>,
}

enum Seen {
    NoDeclaration { site: String, callee: String },
    Outside(Site),
}

fn callee_text(site: P<Node>) -> String {
    let file = file_of(site);
    let text = file.text();
    let callee = match site.kind() {
        Kind::CallExpression | Kind::NewExpression => site.expression(),
        Kind::TaggedTemplateExpression => Some(site.as_tagged_template_expression().tag()),
        Kind::JsxOpeningElement | Kind::JsxSelfClosingElement => Some(site.tag_name()),
        _ => None,
    };
    callee.map_or("?".into(), |c| {
        squash(&text_of(text, c), 80).replace('\t', " ")
    })
}

/// The calls in the callee's spine, and the first call of the chain: for `f(a)(b)` the depth is 1 and the base is `f(a)`; for `f(a)` it is 0 and the call itself.
fn spine_base(site: P<Node>) -> (u32, P<Node>) {
    let mut depth = 0;
    let mut cur = site;
    loop {
        let Some(mut callee) = (match cur.kind() {
            Kind::CallExpression | Kind::NewExpression => cur.expression(),
            _ => None,
        }) else {
            break;
        };
        while matches!(
            callee.kind(),
            Kind::ParenthesizedExpression
                | Kind::NonNullExpression
                | Kind::AsExpression
                | Kind::SatisfiesExpression
        ) {
            match callee.expression() {
                Some(e) => callee = e,
                None => break,
            }
        }
        if callee.kind() == Kind::CallExpression {
            depth += 1;
            cur = callee;
        } else {
            break;
        }
    }
    (depth, cur)
}

/// The calls in the callee's spine: for `f(a)(b)` the depth is 1 and the base declaration is the one of `f(a)`; for `f(a)` it is 0 and `f`'s.
fn spine_depth(checker: &mut Checker, site: P<Node>) -> (u32, Option<P<Node>>) {
    let (depth, cur) = spine_base(site);
    (
        depth,
        checker.get_resolved_signature_exported(cur).declaration(),
    )
}

/// The declarations of every call and construct signature of the type of a symbol: the route that does not climb.
fn signature_declarations(checker: &mut Checker, sym: P<Symbol>) -> Vec<P<Node>> {
    let t = if sym.flags().intersects(SymbolFlags::Value) {
        checker.get_type_of_symbol_exported(sym)
    } else {
        checker.get_declared_type_of_symbol_exported(sym)
    };
    let mut out = Vec::new();
    for kind in [SignatureKind::Call, SignatureKind::Construct] {
        for sig in checker.get_signatures_of_type_exported(t, kind) {
            if let Some(d) = sig.declaration() {
                out.push(d);
            }
        }
    }
    out
}

fn is_site(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::CallExpression
            | Kind::NewExpression
            | Kind::TaggedTemplateExpression
            | Kind::JsxOpeningElement
            | Kind::JsxSelfClosingElement
    )
}

/// For every site of the project's own non-test files: what it resolves to. Calls `each` with the site node and what it saw.
fn scan_sites(
    root: &str,
    program: &Program,
    checker: &mut Checker,
    mut each: impl FnMut(P<Node>, Seen),
    counters: &mut Counters,
) {
    for &file in program.get_source_files() {
        if !is_project_census_file(program, file) {
            continue;
        }
        let mut nodes = Vec::new();
        for_each_node(file.as_node(), &mut |n| {
            if is_site(n.kind()) {
                nodes.push(n);
            }
        });
        for n in nodes {
            counters.sites += 1;
            let site = site_of(root, n);
            let callee = callee_text(n);
            let t_lookup = Instant::now();
            let resolved = checker.get_resolved_signature_exported(n);
            let decl = resolved.declaration();
            let climbed = decl.and_then(climb);
            counters.lookup += t_lookup.elapsed();
            let Some(decl) = decl else {
                counters.no_declaration += 1;
                each(n, Seen::NoDeclaration { site, callee });
                continue;
            };
            let dfile = file_of(decl);
            let Some(package) = package_of(program, dfile) else {
                counters.project += 1;
                continue;
            };
            let Some(c) = climbed else {
                counters.unnamed += 1;
                each(
                    n,
                    Seen::NoDeclaration {
                        site: site.clone(),
                        callee: format!("{callee} (unnamed declaration {:?})", decl.kind()),
                    },
                );
                continue;
            };
            let class = class_of(checker, decl);
            let flags = flags_at(checker, program, n);
            let (syn_depth, base_decl) = spine_depth(checker, n);
            each(
                n,
                Seen::Outside(Site {
                    node: n,
                    decl,
                    site,
                    callee,
                    package,
                    file: file_in_package(dfile.file_name()),
                    name: c.name,
                    depth: c.depth,
                    class,
                    flags,
                    terminal: c.terminal,
                    syn_depth,
                    base_decl,
                }),
            );
        }
    }
}

#[derive(Default)]
struct Counters {
    lookup: Duration,
    sites: usize,
    no_declaration: usize,
    project: usize,
    unnamed: usize,
}

// ---------------------------------------------------------------------------------------------------- census

#[derive(Default)]
struct Agg {
    sites: usize,
    dash_sites: usize,
    rows: BTreeSet<String>,
    rbn: BTreeSet<String>,
    differ: usize,
    classes: BTreeSet<Class>,
    flags: [usize; 8],
}

type Key = (String, String, String, u32);

fn flag_string(counts: &[usize; 8]) -> String {
    FLAGS
        .iter()
        .zip(counts)
        .map(|(c, n)| format!("{c}{n}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Every spelling `module name` of every signature declaration of the exports of the modules the project's files import, and of the bare packages.
fn build_row_index(
    ctx: &Ctx,
    checker: &mut Checker,
    index: &mut HashMap<P<Node>, BTreeSet<String>>,
    names: &mut HashMap<P<Symbol>, BTreeSet<String>>,
) -> usize {
    let mut modules: BTreeSet<String> = BTreeSet::new();
    let mut packages: BTreeSet<String> = BTreeSet::new();
    for &file in ctx.program.get_source_files() {
        if !is_project_census_file(ctx.program, file) {
            continue;
        }
        for &spec in file.imports() {
            let text = spec.text();
            if text.starts_with('.') || text.starts_with('/') {
                continue;
            }
            let Some(r) = ctx
                .program
                .get_resolved_module_from_module_specifier(file, spec)
            else {
                continue;
            };
            if !r.is_resolved() {
                continue;
            }
            if let Some(pkg) = package_in_node_modules(r.resolved_file_name) {
                modules.insert(text.to_string());
                packages.insert(pkg);
            }
        }
    }
    modules.extend(packages);
    let mut walked = 0;
    for module in &modules {
        let Module::File(file, _) = find_module(
            ctx.program,
            ctx.host,
            ctx.options.clone(),
            &ctx.containing,
            module,
            &ctx.seen,
        ) else {
            continue;
        };
        let Some(exports) = module_exports(checker, file) else {
            continue;
        };
        walked += 1;
        let mut exports: Vec<_> = exports.into_iter().collect();
        exports.sort_by_key(|e| e.name());
        for e in exports {
            if e.name() == "export=" {
                continue;
            }
            let mut stack = Vec::new();
            collect_row_names(
                checker,
                e,
                e.name().to_string(),
                0,
                &mut stack,
                module,
                index,
                names,
            );
        }
    }
    walked
}

fn collect_row_names(
    checker: &mut Checker,
    sym: P<Symbol>,
    name: String,
    depth: usize,
    stack: &mut Vec<P<Symbol>>,
    module: &str,
    index: &mut HashMap<P<Node>, BTreeSet<String>>,
    names: &mut HashMap<P<Symbol>, BTreeSet<String>>,
) {
    let sym = resolve_alias(checker, sym);
    let sym = canon(checker, sym);
    names
        .entry(sym)
        .or_default()
        .insert(format!("{module} {name}"));
    for d in signature_declarations(checker, sym) {
        index
            .entry(d)
            .or_default()
            .insert(format!("{module} {name}"));
    }
    if depth >= 4 || stack.contains(&sym) {
        return;
    }
    stack.push(sym);
    let mut children: Vec<(String, P<Symbol>)> = Vec::new();
    for table in [sym.exports(), sym.members()].into_iter().flatten() {
        table.for_each(|n, c| {
            if n != "prototype" && n != "export=" && n != "__proto__" {
                children.push((n.to_string(), c));
            }
        });
    }
    children.sort_by(|a, b| a.0.cmp(&b.0));
    for (n, c) in children {
        collect_row_names(
            checker,
            c,
            format!("{name}.{n}"),
            depth + 1,
            stack,
            module,
            index,
            names,
        );
    }
    stack.pop();
}

// ---------------------------------------------------------------------------------------------------- the second route: by name

fn strip_expr(mut n: P<Node>) -> P<Node> {
    while matches!(
        n.kind(),
        Kind::ParenthesizedExpression
            | Kind::NonNullExpression
            | Kind::AsExpression
            | Kind::SatisfiesExpression
    ) {
        match n.expression() {
            Some(e) => n = e,
            None => break,
        }
    }
    n
}

/// The node the callee of a call-like node is named by: the identifier, or the name of a property access.
fn callee_name_node(site: P<Node>) -> Option<P<Node>> {
    let callee = match site.kind() {
        Kind::CallExpression | Kind::NewExpression => site.expression()?,
        Kind::TaggedTemplateExpression => site.as_tagged_template_expression().tag(),
        Kind::JsxOpeningElement | Kind::JsxSelfClosingElement => site.tag_name(),
        _ => return None,
    };
    let c = strip_expr(callee);
    Some(match c.kind() {
        Kind::PropertyAccessExpression => c.as_property_access_expression().name(),
        Kind::ElementAccessExpression => c.as_element_access_expression().argument_expression(),
        _ => c,
    })
}

/// The symbol a name node stands for, aliases followed until they stop changing.
fn symbol_of_name(checker: &mut Checker, n: P<Node>) -> Option<P<Symbol>> {
    let mut s = checker.get_symbol_at_location_exported(n)?;
    for _ in 0..8 {
        if !s.flags().intersects(SymbolFlags::Alias) {
            break;
        }
        let t = checker.get_aliased_symbol(s);
        if t == s {
            break;
        }
        s = t;
    }
    Some(s)
}

/// One symbol per declared thing: an instantiated member (`Array<number>.map`) becomes the member the library wrote.
fn canon(checker: &mut Checker, s: P<Symbol>) -> P<Symbol> {
    if let Some(d) = s.declarations().first()
        && let Some(c) = checker.get_symbol_of_declaration_exported(*d)
    {
        return checker.get_merged_symbol_exported(c);
    }
    checker.get_merged_symbol_exported(s)
}

fn is_project_symbol_decl(program: &Program, d: P<Node>) -> bool {
    package_of(program, file_of(d)).is_none()
}

#[derive(Default)]
struct ByName {
    sym: Option<P<Symbol>>,
    /// the symbol was found and every declaration of it is in project code
    local: bool,
    /// no symbol, or a symbol with no declaration
    unknown: bool,
    spellings: BTreeSet<String>,
    decls: Vec<P<Node>>,
}

impl ByName {
    fn external(&self) -> bool {
        !self.local && !self.unknown
    }
    /// `.`, the spellings joined, or `-`
    fn text(&self) -> String {
        if self.local {
            ".".into()
        } else if self.spellings.is_empty() {
            "-".into()
        } else {
            self.spellings.iter().cloned().collect::<Vec<_>>().join(",")
        }
    }
    /// the column as a set: `.` is a member, `-` is the empty set
    fn as_set(&self) -> BTreeSet<String> {
        if self.local {
            BTreeSet::from([".".to_string()])
        } else {
            self.spellings.clone()
        }
    }
}

struct Namer {
    /// symbol -> every `module name` that is an export (or member of an export) whose symbol, after alias resolution, is this one
    names: HashMap<P<Symbol>, BTreeSet<String>>,
    bundled: HashMap<String, Option<HashSet<P<Node>>>>,
}

impl Namer {
    fn new(names: HashMap<P<Symbol>, BTreeSet<String>>) -> Namer {
        Namer {
            names,
            bundled: HashMap::new(),
        }
    }

    /// The spellings of the callee of the first call of the chain `site` belongs to, with `()` once per call after the first.
    fn by_name(&mut self, ctx: &Ctx, checker: &mut Checker, site: P<Node>) -> ByName {
        let (depth, base) = spine_base(site);
        let Some(sym) = callee_name_node(base).and_then(|n| symbol_of_name(checker, n)) else {
            return ByName {
                unknown: true,
                ..ByName::default()
            };
        };
        let sym = canon(checker, sym);
        let decls: Vec<P<Node>> = sym.declarations().to_vec();
        if decls.is_empty() {
            return ByName {
                unknown: true,
                ..ByName::default()
            };
        }
        if decls
            .iter()
            .all(|d| is_project_symbol_decl(ctx.program, *d))
        {
            return ByName {
                local: true,
                sym: Some(sym),
                decls,
                ..ByName::default()
            };
        }
        let suffix = "()".repeat(depth as usize);
        let mut spellings = BTreeSet::new();
        let bundled_decl = decls
            .iter()
            .find(|d| package_of(ctx.program, file_of(**d)).as_deref() == Some(BUNDLED));
        if let Some(d) = bundled_decl {
            if let Some(path) = climb(*d).map(|c| c.name) {
                let mut candidates = vec![path.clone()];
                if let Some(stripped) = path.strip_suffix("Constructor") {
                    candidates.push(stripped.to_string());
                }
                for c in candidates {
                    let found = self.bundled.entry(c.clone()).or_insert_with(|| {
                        match match_pair(ctx, checker, BUNDLED, &c) {
                            Pair::Found { decls, .. } => Some(decls.into_iter().collect()),
                            _ => None,
                        }
                    });
                    if found
                        .as_ref()
                        .is_some_and(|f| decls.iter().any(|d| f.contains(d)))
                    {
                        spellings.insert(format!("{BUNDLED} {c}{suffix}"));
                    }
                }
            }
        } else if let Some(names) = self.names.get(&sym) {
            for n in names {
                spellings.insert(format!("{n}{suffix}"));
            }
        }
        ByName {
            sym: Some(sym),
            spellings,
            decls,
            ..ByName::default()
        }
    }
}

/// `package:file in package:line` of a declaration.
fn sig_line(program: &Program, decl: P<Node>) -> String {
    let f = file_of(decl);
    let pkg = package_of(program, f).unwrap_or_else(|| "project".into());
    let text = f.text();
    format!(
        "{pkg}:{}:{}",
        file_in_package(f.file_name()),
        line_of(text, start_of(text, decl))
    )
}

/// The file each module specifier of the export index resolves to.
fn module_files(ctx: &Ctx, checker: &mut Checker, namer: &Namer) -> HashMap<String, String> {
    let mut modules: BTreeSet<&str> = BTreeSet::new();
    for set in namer.names.values() {
        for n in set {
            if let Some((m, _)) = n.split_once(' ') {
                modules.insert(m);
            }
        }
    }
    let mut out = HashMap::new();
    for m in modules {
        if let Module::File(f, _) = find_module(
            ctx.program,
            ctx.host,
            ctx.options.clone(),
            &ctx.containing,
            m,
            &ctx.seen,
        ) {
            out.insert(m.to_string(), f.file_name().to_string());
        }
    }
    let _ = checker;
    out
}

/// What the chain base of a call names, §3.3a: `module name` (module = the one that declares it), `.`, `-`, or `?package:file name`.
enum Base {
    Library(String),
    Held,
    NoName,
    Unspelled(String),
}

impl Base {
    fn text(&self) -> &str {
        match self {
            Base::Library(s) | Base::Unspelled(s) => s,
            Base::Held => ".",
            Base::NoName => "-",
        }
    }
}

impl Namer {
    fn base(
        &mut self,
        ctx: &Ctx,
        checker: &mut Checker,
        site: P<Node>,
        module_file: &HashMap<String, String>,
    ) -> Base {
        let bn = self.by_name(ctx, checker, site);
        if bn.local {
            return Base::Held;
        }
        if bn.unknown {
            return Base::NoName;
        }
        let (depth, _) = spine_base(site);
        let suffix = "()".repeat(depth as usize);
        let decl_files: BTreeSet<String> = bn
            .decls
            .iter()
            .map(|d| file_of(*d).file_name().to_string())
            .collect();
        let bundled = bn
            .decls
            .iter()
            .any(|d| package_of(ctx.program, file_of(*d)).as_deref() == Some(BUNDLED));
        let kept: Vec<String> = bn
            .spellings
            .iter()
            .filter(|sp| {
                bundled
                    || sp
                        .split_once(' ')
                        .and_then(|(m, _)| module_file.get(m))
                        .is_some_and(|f| decl_files.contains(f))
            })
            .cloned()
            .collect();
        if !kept.is_empty() {
            return Base::Library(kept.join(","));
        }
        let d0 = bn.decls[0];
        let pkg = package_of(ctx.program, file_of(d0)).unwrap_or_else(|| "?".into());
        let from_index = bn.sym.and_then(|s| self.names.get(&s)).and_then(|set| {
            set.iter()
                .filter_map(|n| n.split_once(' ').map(|(_, p)| p.to_string()))
                .min_by_key(|p| (p.len(), p.clone()))
        });
        let name = from_index
            .or_else(|| climb(d0).map(|c| c.name))
            .unwrap_or_else(|| "?".into());
        Base::Unspelled(format!(
            "?{pkg}:{} {name}{suffix}",
            file_in_package(file_of(d0).file_name())
        ))
    }
}

fn census(args: &[String]) {
    let dir = args.first().expect("census <dir> [--out file]");
    let out = args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1));
    let check_rows = args.iter().any(|a| a == "--check-rows");
    with_program(dir, |root, program, checker, host| {
        let t = Instant::now();
        let ctx = make_ctx(root, program, host);
        let mut lines = String::new();
        let mut agg: BTreeMap<Key, Agg> = BTreeMap::new();
        let mut counters = Counters::default();
        let mut class_sites: BTreeMap<Class, usize> = BTreeMap::new();
        let (mut fn_sites, mut cm_sites, mut external_sites) = (0usize, 0usize, 0usize);
        let mut no_decl_list: BTreeMap<String, usize> = BTreeMap::new();
        let mut all: Vec<Seen> = Vec::new();
        scan_sites(
            root,
            program,
            checker,
            |_, seen| all.push(seen),
            &mut counters,
        );

        let t_rows = Instant::now();
        let mut index: HashMap<P<Node>, BTreeSet<String>> = HashMap::new();
        let mut names: HashMap<P<Symbol>, BTreeSet<String>> = HashMap::new();
        let modules_walked = build_row_index(&ctx, checker, &mut index, &mut names);
        let mut namer = Namer::new(names);
        let module_file = module_files(&ctx, checker, &namer);
        // 1c: base, sig, and the forms table
        let (mut base_lib, mut base_held, mut base_none) = (0usize, 0usize, 0usize);
        let mut base_q: BTreeMap<String, usize> = BTreeMap::new();
        let mut forms: BTreeMap<String, BTreeMap<u32, BTreeMap<String, usize>>> = BTreeMap::new();
        let index_time = t_rows.elapsed();
        // the bundled libraries: the global path, as `resolve` finds it
        let mut bundled_cache: HashMap<String, HashSet<P<Node>>> = HashMap::new();
        let mut spellings_of = |checker: &mut Checker, s: &Site| -> BTreeSet<String> {
            let Some(base) = s.base_decl else {
                return BTreeSet::new();
            };
            if s.package == BUNDLED {
                let mut candidates = vec![s.name.clone()];
                if let Some(stripped) = s.name.strip_suffix("Constructor") {
                    candidates.push(stripped.to_string());
                }
                let mut out = BTreeSet::new();
                for c in candidates {
                    let sigs = bundled_cache.entry(c.clone()).or_insert_with(|| {
                        match match_pair(&ctx, checker, BUNDLED, &c) {
                            Pair::Found { sigs, .. } => sigs.into_iter().collect(),
                            _ => HashSet::new(),
                        }
                    });
                    if sigs.contains(&base) {
                        out.insert(format!(
                            "{BUNDLED} {c}{}",
                            "()".repeat(s.syn_depth as usize)
                        ));
                    }
                }
                return out;
            }
            index
                .get(&base)
                .map(|names| {
                    names
                        .iter()
                        .map(|n| format!("{n}{}", "()".repeat(s.syn_depth as usize)))
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut site_rows: Vec<(P<Node>, u32, BTreeSet<String>)> = Vec::new();
        let mut site_rbn: Vec<(Vec<P<Node>>, u32, BTreeSet<String>)> = Vec::new();
        // compare: sites where the columns differ, sites with exactly one spelling per column, and `.` / `-` sites of row-by-name
        let (
            mut differ_sites,
            mut row_single,
            mut rbn_single,
            mut rbn_dot,
            mut rbn_dash,
            mut row_dash,
        ) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
        for seen in &all {
            match seen {
                Seen::NoDeclaration { site, callee } => {
                    let _ = writeln!(lines, "no-declaration\t{site}\t{callee}");
                    *no_decl_list.entry(callee.clone()).or_default() += 1;
                }
                Seen::Outside(s) => {
                    let rows = spellings_of(checker, s);
                    let bn = namer.by_name(&ctx, checker, s.node);
                    let rbn_set = bn.as_set();
                    let rbn_text = bn.text();
                    let base = namer.base(&ctx, checker, s.node, &module_file);
                    let sig = sig_line(program, s.decl);
                    match &base {
                        Base::Library(_) => base_lib += 1,
                        Base::Held => base_held += 1,
                        Base::NoName => base_none += 1,
                        Base::Unspelled(t) => *base_q.entry(t.clone()).or_default() += 1,
                    }
                    if matches!(base, Base::Library(_) | Base::Unspelled(_)) {
                        let key = base
                            .text()
                            .split(',')
                            .map(|x| x.trim_end_matches("()"))
                            .collect::<Vec<_>>()
                            .join(",");
                        *forms
                            .entry(key)
                            .or_default()
                            .entry(s.syn_depth)
                            .or_default()
                            .entry(sig.clone())
                            .or_default() += 1;
                    }
                    if rows != rbn_set {
                        differ_sites += 1;
                    }
                    row_single += usize::from(rows.len() == 1);
                    row_dash += usize::from(rows.is_empty());
                    rbn_single += usize::from(!bn.local && bn.spellings.len() == 1);
                    rbn_dot += usize::from(bn.local);
                    rbn_dash += usize::from(!bn.local && bn.spellings.is_empty());
                    if !bn.local && !bn.spellings.is_empty() {
                        site_rbn.push((bn.decls.clone(), s.syn_depth, bn.spellings.clone()));
                    }
                    let row_text = if rows.is_empty() {
                        "-".to_string()
                    } else {
                        rows.iter().cloned().collect::<Vec<_>>().join(",")
                    };
                    let flag_text: String = FLAGS
                        .iter()
                        .zip(s.flags)
                        .filter(|(_, on)| *on)
                        .map(|(c, _)| *c)
                        .collect();
                    let _ = writeln!(
                        lines,
                        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                        s.site,
                        s.callee,
                        s.package,
                        s.file,
                        s.name,
                        s.depth,
                        s.class.label(),
                        flag_text,
                        row_text,
                        rbn_text,
                        base.text(),
                        sig
                    );
                    external_sites += 1;
                    *class_sites.entry(s.class).or_default() += 1;
                    if s.flags[0] || s.flags[1] {
                        fn_sites += 1;
                    }
                    if s.flags[4] || s.flags[5] {
                        cm_sites += 1;
                    }
                    let a = agg
                        .entry((s.package.clone(), s.file.clone(), s.name.clone(), s.depth))
                        .or_default();
                    a.sites += 1;
                    a.differ += usize::from(rows != rbn_set);
                    a.rbn.extend(rbn_set.iter().cloned());
                    a.classes.insert(s.class);
                    if rows.is_empty() {
                        a.dash_sites += 1;
                    }
                    if let Some(b) = s.base_decl {
                        site_rows.push((b, s.syn_depth, rows.clone()));
                    }
                    a.rows.extend(rows);
                    for (i, on) in s.flags.iter().enumerate() {
                        if *on {
                            a.flags[i] += 1;
                        }
                    }
                }
            }
        }
        let mut summary = String::new();
        let mut rows: Vec<(&Key, &Agg)> = agg.iter().collect();
        rows.sort_by(|a, b| b.1.sites.cmp(&a.1.sites).then_with(|| a.0.cmp(b.0)));
        let line_of_agg = |k: &Key, a: &Agg| {
            let classes = a
                .classes
                .iter()
                .map(|c| c.label())
                .collect::<Vec<_>>()
                .join("/");
            let row = if a.rows.is_empty() {
                "-".to_string()
            } else {
                a.rows.iter().cloned().collect::<Vec<_>>().join(",")
            };
            let rbn = if a.rbn.is_empty() {
                "-".to_string()
            } else {
                a.rbn.iter().cloned().collect::<Vec<_>>().join(",")
            };
            format!(
                "{} | {} | {} | {} | {} | {} | {} | {} | {}",
                a.sites,
                k.0,
                k.1,
                k.2,
                k.3,
                classes,
                flag_string(&a.flags),
                row,
                rbn
            )
        };
        let _ = writeln!(
            summary,
            "== summary: sites | package | file | name | depth | class | flags | row | row-by-name"
        );
        for (k, a) in &rows {
            let _ = writeln!(summary, "{}", line_of_agg(k, a));
        }
        let mut per_package: BTreeMap<&str, (usize, usize, usize, usize)> = BTreeMap::new();
        for (k, a) in &rows {
            let e = per_package.entry(k.0.as_str()).or_default();
            e.0 += a.sites;
            e.1 += 1;
            e.2 += a.dash_sites;
            e.3 += usize::from(a.rows.is_empty());
        }
        let mut pk: Vec<_> = per_package.into_iter().collect();
        pk.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(b.0)));
        let _ = writeln!(
            summary,
            "\n== per package: package | sites | declarations | sites with `-` | declarations with `-`"
        );
        for (p, (s, d, ds, dd)) in pk {
            let _ = writeln!(summary, "{p} | {s} | {d} | {ds} | {dd}");
        }
        let _ = writeln!(summary, "\n== totals");
        let _ = writeln!(summary, "sites in project files: {}", counters.sites);
        let _ = writeln!(
            summary,
            "sites with a declaration outside the project: {external_sites}"
        );
        let _ = writeln!(
            summary,
            "different declarations (package, file, name, depth): {}",
            agg.len()
        );
        for c in [Class::One, Class::Two, Class::R, Class::Three] {
            let _ = writeln!(
                summary,
                "class {}: {}",
                c.label(),
                class_sites.get(&c).copied().unwrap_or(0)
            );
        }
        let _ = writeln!(
            summary,
            "sites with flag F or N (a project function goes in): {fn_sites}"
        );
        let _ = writeln!(
            summary,
            "sites with flag C or M (the value is used): {cm_sites}"
        );
        let _ = writeln!(
            summary,
            "no-declaration: {} (of which unnamed declaration: {}); declaration in the project: {}",
            counters.no_declaration, counters.unnamed, counters.project
        );
        let dash_sites: usize = rows.iter().map(|(_, a)| a.dash_sites).sum();
        let dash_decls = rows.iter().filter(|(_, a)| a.rows.is_empty()).count();
        let _ = writeln!(
            summary,
            "row `-`: {dash_sites} sites, {dash_decls} summary lines (declarations)"
        );
        let _ = writeln!(summary, "\n== compare: row against row-by-name");
        let _ = writeln!(
            summary,
            "sites where the two columns give different sets: {differ_sites} of {external_sites}"
        );
        let _ = writeln!(
            summary,
            "sites with exactly one spelling: row {row_single}, row-by-name {rbn_single}"
        );
        let _ = writeln!(
            summary,
            "sites with `-`: row {row_dash}, row-by-name {rbn_dash}; sites with `.` (a project callee): row-by-name {rbn_dot}"
        );
        let show = |set: &BTreeSet<String>| {
            let n = set.len();
            let mut v: Vec<String> = set.iter().take(6).cloned().collect();
            if n > 6 {
                v.push(format!("(+{} more)", n - 6));
            }
            if v.is_empty() {
                "-".to_string()
            } else {
                format!("[{n}] {}", v.join(","))
            }
        };
        let mut by_differ: Vec<(&Key, &Agg)> =
            rows.iter().copied().filter(|(_, a)| a.differ > 0).collect();
        by_differ.sort_by(|a, b| b.1.differ.cmp(&a.1.differ).then_with(|| a.0.cmp(b.0)));
        let _ = writeln!(
            summary,
            "top 20 summary lines by sites that differ: differ/sites | package | file | name | depth || row || row-by-name"
        );
        for (k, a) in by_differ.iter().take(20) {
            let _ = writeln!(
                summary,
                "{}/{} | {} | {} | {} | {} || {} || {}",
                a.differ,
                a.sites,
                k.0,
                k.1,
                k.2,
                k.3,
                show(&a.rows),
                show(&a.rbn)
            );
        }
        let _ = writeln!(
            summary,
            "summary lines where row-by-name gives more than three spellings (top 30 by sites):"
        );
        for (k, a) in rows
            .iter()
            .filter(|(_, a)| a.rbn.iter().filter(|x| *x != ".").count() > 3)
            .take(30)
        {
            let _ = writeln!(
                summary,
                "{} | {} | {} | {} | {} || row-by-name {}",
                a.sites,
                k.0,
                k.1,
                k.2,
                k.3,
                show(&a.rbn)
            );
        }
        let _ = writeln!(summary, "\n== top 10 summary lines with row `-`");
        for (k, a) in rows.iter().filter(|(_, a)| a.rows.is_empty()).take(10) {
            let _ = writeln!(summary, "{}", line_of_agg(k, a));
        }
        let mut nd: Vec<_> = no_decl_list.into_iter().collect();
        nd.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let _ = writeln!(summary, "\n== no-declaration by callee text (top 20)");
        for (c, n) in nd.iter().take(20) {
            let _ = writeln!(summary, "{n} | {c}");
        }
        let _ = writeln!(
            summary,
            "\n== base: what the chain base's callee names (03 3.3a)"
        );
        let q_total: usize = base_q.values().sum();
        let _ = writeln!(
            summary,
            "library (declaring module spelled): {base_lib}; `.` (a project declaration, held): {base_held}; `-` (no name): {base_none}; `?` (no known specifier resolves to the declaring file): {q_total} sites, {} different lines",
            base_q.len()
        );
        let mut qv: Vec<_> = base_q.iter().collect();
        qv.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let _ = writeln!(summary, "top 10 `?` lines:");
        for (l, n) in qv.iter().take(10) {
            let _ = writeln!(summary, "  {n:6} {l}");
        }
        // names with forms: more than one sig line under one count of `()`
        let mut with_forms: Vec<(usize, &String, String)> = Vec::new();
        for (name, per) in &forms {
            let mut total = 0usize;
            let mut detail = Vec::new();
            let mut multi = false;
            for (d, sigs) in per {
                let n: usize = sigs.values().sum();
                total += n;
                multi |= sigs.len() > 1;
                detail.push(format!("()x{d}: {n} sites, {} sig lines", sigs.len()));
            }
            if multi {
                with_forms.push((total, name, detail.join("; ")));
            }
        }
        with_forms.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
        let _ = writeln!(
            summary,
            "\n== names with forms (more than one sig line under one count of `()`): {} of {} names",
            with_forms.len(),
            forms.len()
        );
        for (total, name, detail) in &with_forms {
            let _ = writeln!(summary, "{total} | {name} | {detail}");
        }
        let _ = writeln!(
            summary,
            "\n== forms table: name, then per count of `()` its sites and the sig lines used (most first)"
        );
        for (name, per) in &forms {
            let _ = writeln!(summary, "{name}");
            for (d, sigs) in per {
                let n: usize = sigs.values().sum();
                let mut v: Vec<_> = sigs.iter().collect();
                v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
                let _ = writeln!(
                    summary,
                    "  {d} `()`: {n} sites; {}",
                    v.iter()
                        .map(|(l, c)| format!("{l} x{c}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
        }
        if check_rows {
            let mut cache: HashMap<String, Option<(HashSet<P<Node>>, u32)>> = HashMap::new();
            let (mut checked, mut failed) = (0usize, 0usize);
            let mut examples: Vec<String> = Vec::new();
            for (base, depth, spellings) in &site_rows {
                if spellings.is_empty() {
                    continue;
                }
                checked += 1;
                let mut bad = None;
                for sp in spellings {
                    let entry = cache.entry(sp.clone()).or_insert_with(|| {
                        let (module, name) = sp.split_once(' ')?;
                        match match_pair(&ctx, checker, module, name) {
                            Pair::Found { sigs, depth, .. } => {
                                Some((sigs.into_iter().collect(), depth))
                            }
                            _ => None,
                        }
                    });
                    let ok = entry
                        .as_ref()
                        .is_some_and(|(sigs, d)| sigs.contains(base) && d == depth);
                    if !ok {
                        bad = Some(sp.clone());
                        break;
                    }
                }
                if let Some(sp) = bad {
                    failed += 1;
                    if examples.len() < 10 {
                        examples.push(sp);
                    }
                }
            }
            let _ = writeln!(
                summary,
                "\n== check-rows (row): {checked} sites with a spelling; not matched by a spelling printed for them: {failed}"
            );
            for e in examples {
                let _ = writeln!(summary, "   e.g. {e}");
            }
        }
        if check_rows {
            let mut cache: HashMap<String, Option<(HashSet<P<Node>>, u32)>> = HashMap::new();
            let (mut checked, mut failed) = (0usize, 0usize);
            let mut examples: Vec<String> = Vec::new();
            for (decls, depth, spellings) in &site_rbn {
                checked += 1;
                let mut bad = None;
                for sp in spellings {
                    let entry = cache.entry(sp.clone()).or_insert_with(|| {
                        let (module, name) = sp.split_once(' ')?;
                        match match_pair(&ctx, checker, module, name) {
                            Pair::Found { decls, depth, .. } => {
                                Some((decls.into_iter().collect(), depth))
                            }
                            _ => None,
                        }
                    });
                    let ok = entry.as_ref().is_some_and(|(found, d)| {
                        d == depth && decls.iter().any(|x| found.contains(x))
                    });
                    if !ok {
                        bad = Some(sp.clone());
                        break;
                    }
                }
                if let Some(sp) = bad {
                    failed += 1;
                    if examples.len() < 10 {
                        examples.push(sp);
                    }
                }
            }
            let _ = writeln!(
                summary,
                "\n== check-rows (row-by-name): {checked} sites with a spelling; not matched by a spelling printed for them: {failed}"
            );
            for e in examples {
                let _ = writeln!(summary, "   e.g. {e}");
            }
        }
        let _ = writeln!(
            summary,
            "\ncensus time: {:?} (row index {:?}, {modules_walked} modules walked, {} declarations indexed); signature + climb alone {:?} ({:?} a site)",
            t.elapsed(),
            index_time,
            index.len(),
            counters.lookup,
            counters.lookup / counters.sites.max(1) as u32
        );
        match out {
            Some(path) => {
                std::fs::write(path, &lines).expect("write out");
                eprintln!("lines written to {path}");
            }
            None => print!("{lines}"),
        }
        println!("{summary}");
    });
}

// ---------------------------------------------------------------------------------------------------- resolve

/// The symbols one name can be: `a.b.c` walks `a` from the module's exports, then `b` in the exports or members of what it is.
fn walk(checker: &mut Checker, exports: Vec<P<Symbol>>, path: &[&str]) -> Vec<P<Symbol>> {
    let mut current: Vec<P<Symbol>> = exports
        .into_iter()
        .filter(|s| s.name() == path[0])
        .collect();
    for seg in &path[1..] {
        let mut next = Vec::new();
        for s in current {
            let s = resolve_alias(checker, s);
            let s = checker.get_merged_symbol_exported(s);
            if let Some(table) = s.exports()
                && let Some(m) = table.lookup(seg)
            {
                next.push(resolve_alias(checker, m));
            }
            if let Some(table) = s.members()
                && let Some(m) = table.lookup(seg)
            {
                next.push(resolve_alias(checker, m));
            }
        }
        current = next;
    }
    current
        .into_iter()
        .map(|s| resolve_alias(checker, s))
        .collect()
}

fn resolve_alias(checker: &mut Checker, s: P<Symbol>) -> P<Symbol> {
    if s.flags().intersects(SymbolFlags::Alias) {
        checker.get_aliased_symbol(s)
    } else {
        s
    }
}

enum Module {
    Bundled,
    File(P<tsrs_ast::SourceFile>, String),
    Idle(String),
}

fn find_module(
    program: &Program,
    host: &ConfigHost,
    options: P<CompilerOptions>,
    containing: &str,
    module: &str,
    seen: &HashMap<String, String>,
) -> Module {
    if module == BUNDLED {
        return Module::Bundled;
    }
    // route 1: a file of the program imports exactly this specifier: the program's own table has the answer
    if let Some(file) = seen.get(module) {
        if let Some(f) = program.get_source_file(file) {
            return Module::File(f, format!("{file} (from the program's resolved modules)"));
        }
    }
    // route 2: ask the resolver, as an import written in a project file would
    let resolver = tsrs_module::new_resolver(ResolverOptions {
        host,
        compiler_options: options,
        typings_location: String::new(),
        project_name: String::new(),
        extra_extensions: Vec::new(),
        package_json_cache: None,
    });
    match resolver.resolve_module_name(module, containing, RESOLUTION_MODE_ESM, None) {
        Ok((resolved, _)) if resolved.is_resolved() => {
            let name = resolved.resolved_file_name;
            match program.get_source_file(name) {
                Some(f) => Module::File(f, format!("{name} (from the resolver)")),
                None => Module::Idle(format!("{name} resolves but is not a file of the program")),
            }
        }
        Ok(_) => Module::Idle("does not resolve".into()),
        Err(e) => Module::Idle(format!("resolver error: {e}")),
    }
}

fn kind_line(d: P<Node>) -> String {
    let file = file_of(d);
    let text = file.text();
    let name = file.file_name();
    let short = name.rsplit_once("/node_modules/").map_or_else(
        || name.rsplit('/').next().unwrap_or(name).to_string(),
        |(_, r)| r.to_string(),
    );
    format!(
        "{short}:{} {:?}",
        line_of(text, start_of(text, d)),
        d.kind()
    )
}

/// What a pair of a list needs besides the program: the specifiers the program's files wrote, and a file to resolve from.
struct Ctx<'a> {
    program: &'a Program,
    host: &'a ConfigHost,
    options: P<CompilerOptions>,
    containing: String,
    seen: HashMap<String, String>,
}

fn make_ctx<'a>(root: &str, program: &'a Program, host: &'a ConfigHost) -> Ctx<'a> {
    let mut seen: HashMap<String, String> = HashMap::new();
    for cache in program.get_resolved_modules().values() {
        for (key, r) in cache.iter() {
            if r.is_resolved() {
                seen.entry(key.name.to_string())
                    .or_insert_with(|| r.resolved_file_name.to_string());
            }
        }
    }
    let containing = program
        .get_source_files()
        .iter()
        .map(|f| f.file_name().to_string())
        .find(|n| {
            !n.contains("/node_modules/") && !n.starts_with("bundled:") && !n.ends_with(".d.ts")
        })
        .unwrap_or_else(|| format!("{root}/index.ts"));
    Ctx {
        program,
        host,
        options: program.options(),
        containing,
        seen,
    }
}

enum Pair {
    Idle(String),
    Broken,
    Found {
        how: String,
        decls: Vec<P<Node>>,
        sigs: Vec<P<Node>>,
        depth: u32,
    },
}

/// The exports of a module file, `export = X` looked through.
fn module_exports(checker: &mut Checker, file: P<tsrs_ast::SourceFile>) -> Option<Vec<P<Symbol>>> {
    let module_symbol = file.symbol()?;
    let mut exports = checker.get_exports_of_module_exported(module_symbol);
    if let Some(eq) = exports.iter().find(|s| s.name() == "export=").copied() {
        let target = resolve_alias(checker, eq);
        exports = checker.get_exports_of_module_exported(target);
    }
    Some(exports)
}

fn sorted_by_place(mut nodes: Vec<P<Node>>) -> Vec<P<Node>> {
    nodes.sort_by_key(|d| (file_of(*d).file_name().to_string(), d.pos().source_offset()));
    nodes.dedup();
    nodes
}

/// One pair `module name` (the name may end in `()` per call after the first): the state of the row and the declarations it names.
fn match_pair(ctx: &Ctx, checker: &mut Checker, module: &str, name: &str) -> Pair {
    let mut base = name.trim();
    let mut depth = 0u32;
    while let Some(b) = base.strip_suffix("()") {
        base = b;
        depth += 1;
    }
    let path: Vec<&str> = base.split('.').collect();
    let (how, symbols) = match find_module(
        ctx.program,
        ctx.host,
        ctx.options.clone(),
        &ctx.containing,
        module,
        &ctx.seen,
    ) {
        Module::Idle(why) => return Pair::Idle(why),
        Module::Bundled => {
            let Some(global) = checker.get_global_symbol_exported(path[0], SymbolFlags::All, None)
            else {
                return Pair::Broken;
            };
            (
                "the bundled libraries".to_string(),
                walk(checker, vec![global], &path),
            )
        }
        Module::File(file, how) => {
            let Some(exports) = module_exports(checker, file) else {
                return Pair::Idle("the file is not a module".into());
            };
            (how, walk(checker, exports, &path))
        }
    };
    let decls = sorted_by_place(
        symbols
            .iter()
            .flat_map(|s| s.declarations().iter().copied())
            .collect(),
    );
    if decls.is_empty() {
        return Pair::Broken;
    }
    let sigs = sorted_by_place(
        symbols
            .iter()
            .flat_map(|sym| signature_declarations(checker, *sym))
            .collect(),
    );
    Pair::Found {
        how,
        decls,
        sigs,
        depth,
    }
}

/// One site as `resolve` sees it: the three keys the three routes match on.
struct RSite {
    site: String,
    callee: String,
    syn_depth: u32,
    /// the climb: (terminal, climb depth)
    climb_key: Option<(P<Node>, u32)>,
    /// the signatures: (declaration of the base call's signature, calls after the base)
    sig_key: Option<(P<Node>, u32)>,
    /// the name: the declarations of the symbol of the base's callee name
    name_decls: Vec<P<Node>>,
    name_local: bool,
    class: Option<Class>,
    /// the resolved signature's declaration, when it is outside the project
    sig_decl: Option<P<Node>>,
}

fn resolve(args: &[String]) {
    let dir = args.first().expect("resolve <dir> <list>");
    let list = std::fs::read_to_string(args.get(1).expect("list")).expect("list file");
    with_program(dir, |root, program, checker, host| {
        let ctx = make_ctx(root, program, host);
        let (options, containing, seen) = (
            ctx.options.clone(),
            ctx.containing.clone(),
            ctx.seen.clone(),
        );
        let args = args.to_vec();
        let mut counters = Counters::default();
        let mut scanned: Vec<(P<Node>, Seen)> = Vec::new();
        let t_scan = Instant::now();
        scan_sites(
            root,
            program,
            checker,
            |n, seen| scanned.push((n, seen)),
            &mut counters,
        );
        let mut sites: Vec<RSite> = Vec::new();
        for (n, seen) in scanned {
            let (syn, base) = spine_base(n);
            let decls: Vec<P<Node>> = callee_name_node(base)
                .and_then(|x| symbol_of_name(checker, x))
                .map(|sym| sym.declarations().to_vec())
                .unwrap_or_default();
            let name_local =
                !decls.is_empty() && decls.iter().all(|d| is_project_symbol_decl(program, *d));
            sites.push(match seen {
                Seen::Outside(s) => RSite {
                    site: s.site,
                    callee: s.callee,
                    syn_depth: s.syn_depth,
                    climb_key: Some((s.terminal, s.depth)),
                    sig_key: s.base_decl.map(|b| (b, s.syn_depth)),
                    name_decls: decls,
                    name_local,
                    class: Some(s.class),
                    sig_decl: Some(s.decl),
                },
                Seen::NoDeclaration { site, callee } => RSite {
                    site,
                    callee,
                    syn_depth: syn,
                    climb_key: None,
                    sig_key: None,
                    name_decls: decls,
                    name_local,
                    class: None,
                    sig_decl: None,
                },
            });
        }
        eprintln!(
            "scan of sites: {:?} ({} sites); signature + climb alone: {:?} in all",
            t_scan.elapsed(),
            counters.sites,
            counters.lookup
        );

        // per pair: the sites each route matched
        struct PairResult {
            label: String,
            climb: BTreeSet<usize>,
            sig: BTreeSet<usize>,
            name: BTreeSet<usize>,
        }
        let mut results: Vec<PairResult> = Vec::new();
        let t_list = Instant::now();
        let mut pairs = 0usize;
        for line in list.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            pairs += 1;
            let (module, name) = line.split_once(' ').expect("module name");
            println!("== {module} {name}");
            let (how, decls, sig_sorted, depth) = match match_pair(&ctx, checker, module, name) {
                Pair::Idle(why) => {
                    println!("   idle ({why})");
                    continue;
                }
                Pair::Broken => {
                    println!("   broken (the module is there and `{name}` is not)");
                    continue;
                }
                Pair::Found {
                    how,
                    decls,
                    sigs,
                    depth,
                } => (how, decls, sigs, depth),
            };
            println!("   module: {how}");
            for d in &decls {
                println!("   declaration: {}", kind_line(*d));
            }
            let decl_set: HashSet<P<Node>> = decls.iter().copied().collect();
            let sig_set: HashSet<P<Node>> = sig_sorted.iter().copied().collect();
            let mut r = PairResult {
                label: format!("{module} {name}"),
                climb: BTreeSet::new(),
                sig: BTreeSet::new(),
                name: BTreeSet::new(),
            };
            for (i, s) in sites.iter().enumerate() {
                if let Some((t, d)) = s.climb_key
                    && d == depth
                    && decl_set.contains(&t)
                {
                    r.climb.insert(i);
                }
                if let Some((b, d)) = s.sig_key
                    && d == depth
                    && sig_set.contains(&b)
                {
                    r.sig.insert(i);
                }
                if s.syn_depth == depth && s.name_decls.iter().any(|d| decl_set.contains(d)) {
                    r.name.insert(i);
                }
            }
            println!(
                "   sites matched: {} by the climb; {} by the signatures ({} signature declarations: {}); {} by the name",
                r.climb.len(),
                r.sig.len(),
                sig_sorted.len(),
                sig_sorted
                    .iter()
                    .map(|d| kind_line(*d))
                    .collect::<Vec<_>>()
                    .join("; "),
                r.name.len()
            );
            results.push(r);
        }
        let list_time = t_list.elapsed();

        // pairs whose three counts differ
        let show_site = |i: usize, r: &PairResult| {
            let s = &sites[i];
            format!(
                "      {} | {} | matched by:{}{}{}",
                s.site,
                s.callee,
                if r.climb.contains(&i) { " climb" } else { "" },
                if r.sig.contains(&i) {
                    " signatures"
                } else {
                    ""
                },
                if r.name.contains(&i) { " name" } else { "" }
            )
        };
        println!("\n== pairs whose three counts differ (up to 5 sites of each difference)");
        for r in &results {
            if r.climb.len() == r.sig.len() && r.sig.len() == r.name.len() {
                continue;
            }
            println!(
                "{}: climb {}, signatures {}, name {}",
                r.label,
                r.climb.len(),
                r.sig.len(),
                r.name.len()
            );
            let union: BTreeSet<usize> = r
                .climb
                .iter()
                .chain(&r.sig)
                .chain(&r.name)
                .copied()
                .collect();
            let mut by_pattern: BTreeMap<String, Vec<usize>> = BTreeMap::new();
            for i in union {
                let pat = format!(
                    "{}{}{}",
                    if r.climb.contains(&i) { 'C' } else { '-' },
                    if r.sig.contains(&i) { 'S' } else { '-' },
                    if r.name.contains(&i) { 'N' } else { '-' }
                );
                if pat != "CSN" {
                    by_pattern.entry(pat).or_default().push(i);
                }
            }
            for (pat, v) in by_pattern {
                println!(
                    "   matched by {pat} only ({} sites, of which {} have a project name (held), {} have no name):",
                    v.len(),
                    v.iter().filter(|i| sites[**i].name_local).count(),
                    v.iter()
                        .filter(|i| sites[**i].name_decls.is_empty())
                        .count()
                );
                for i in v.iter().take(5) {
                    println!("{}", show_site(*i, r));
                }
            }
        }

        // sites matched by two pairs, per route
        println!("\n== sites matched by two or more pairs of the list, per route");
        for (route, pick) in [("climb", 0usize), ("signatures", 1), ("name", 2)] {
            let mut by_site: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
            for r in &results {
                let set = match pick {
                    0 => &r.climb,
                    1 => &r.sig,
                    _ => &r.name,
                };
                for i in set {
                    by_site.entry(*i).or_default().push(r.label.as_str());
                }
            }
            let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
            for (i, labels) in by_site {
                if labels.len() > 1 {
                    groups.entry(labels.join(" + ")).or_default().push(i);
                }
            }
            println!("route {route}: {} different groups", groups.len());
            for (labels, v) in groups {
                println!("   {labels}: {} sites", v.len());
                for i in v.iter().take(3) {
                    println!("      {} | {}", sites[*i].site, sites[*i].callee);
                }
            }
        }

        // held: the base names a project declaration, the signature is outside the project
        println!(
            "\n== held: the name is a project declaration and the resolved signature is outside the project"
        );
        let held: Vec<&RSite> = sites
            .iter()
            .filter(|s| s.name_local && s.sig_decl.is_some())
            .collect();
        println!("held sites: {} of {}", held.len(), sites.len());
        let mut classes: BTreeMap<&str, usize> = BTreeMap::new();
        let mut by_sig: BTreeMap<String, usize> = BTreeMap::new();
        for s in &held {
            *classes
                .entry(s.class.map_or("?", Class::label))
                .or_default() += 1;
            if let Some(d) = s.sig_decl {
                *by_sig.entry(sig_line(program, d)).or_default() += 1;
            }
        }
        println!(
            "by class of the signature: {}",
            classes
                .iter()
                .map(|(c, n)| format!("{c}: {n}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let mut v: Vec<_> = by_sig.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        println!("top 10 by the signature's declaration:");
        for (l, n) in v.iter().take(10) {
            println!("  {n:6} {l}");
        }

        if let Some(i) = args.iter().position(|a| a == "--exprs") {
            let exprs: Vec<&str> = args[i + 1].split(',').collect();
            type_check(
                program,
                checker,
                &list,
                &exprs,
                options.clone(),
                host,
                &containing,
                &seen,
            );
        }
        let outside = sites.iter().filter(|s| s.sig_decl.is_some()).count();
        let matched_any = |pick: usize| -> usize {
            let mut all: BTreeSet<usize> = BTreeSet::new();
            for r in &results {
                all.extend(match pick {
                    0 => &r.climb,
                    1 => &r.sig,
                    _ => &r.name,
                });
            }
            all.len()
        };
        println!(
            "\nsites outside the project: {outside}; matched by some pair of the list: {} by the climb, {} by the signatures, {} by the name",
            matched_any(0),
            matched_any(1),
            matched_any(2)
        );
        eprintln!("time: {pairs} pairs in {list_time:?}");
    });
}

/// The `[[type]]` case: for each named variable of the project, is its type the declaration a pair of the list found, or does it extend it?
#[allow(clippy::too_many_arguments)]
fn type_check(
    program: &Program,
    checker: &mut Checker,
    list: &str,
    exprs: &[&str],
    options: P<CompilerOptions>,
    host: &ConfigHost,
    containing: &str,
    seen: &HashMap<String, String>,
) {
    println!(
        "\n== [[type]] check: is the type of an expression the declaration, or does it extend it"
    );
    for line in list.lines() {
        let Some((module, name)) = line.trim().split_once(' ') else {
            continue;
        };
        if !name.contains("Key") {
            continue;
        }
        let Module::File(file, _) =
            find_module(program, host, options.clone(), containing, module, seen)
        else {
            continue;
        };
        let Some(module_symbol) = file.symbol() else {
            continue;
        };
        let exports = checker.get_exports_of_module_exported(module_symbol);
        let path: Vec<&str> = name.split('.').collect();
        let targets = walk(checker, exports, &path);
        let Some(&target) = targets.first() else {
            continue;
        };
        let target_type = checker.get_declared_type_of_symbol_exported(target);
        println!(
            "   target: {module} {name} = {}",
            checker.type_to_string_exported(target_type)
        );
        for expr in exprs {
            let mut found = None;
            for &f in program.get_source_files() {
                if !is_project_census_file(program, f) {
                    continue;
                }
                for_each_node(f.as_node(), &mut |n| {
                    if found.is_none()
                        && n.kind() == Kind::VariableDeclaration
                        && n.name()
                            .is_some_and(|x| x.kind() == Kind::Identifier && x.text() == *expr)
                    {
                        found = Some(n);
                    }
                });
            }
            let Some(decl) = found else {
                println!("   {expr}: no variable of that name in the project");
                continue;
            };
            let Some(sym) = checker.get_symbol_of_declaration_exported(decl) else {
                continue;
            };
            let t = checker.get_type_of_symbol_exported(sym);
            let text = checker.type_to_string_exported(t);
            let is_it = t.symbol() == Some(target);
            let mut extends = false;
            let mut stack = vec![t];
            let mut guard = 0;
            while let Some(cur) = stack.pop() {
                guard += 1;
                if guard > 200 {
                    break;
                }
                if cur.symbol() == Some(target) {
                    extends = true;
                    break;
                }
                stack.extend(checker.get_base_types_exported(cur).iter().copied());
            }
            let assignable = checker.is_type_assignable_to_exported(t, target_type);
            println!(
                "   {expr}: type `{text}`; is it: {is_it}; extends it (by base types): {extends}; assignable: {assignable}"
            );
        }
    }
}

/// `imports <dir> <path fragment>`: the import statements of the non-test files whose path contains the fragment: how many resolve to a file, by package.
fn imports(args: &[String]) {
    let dir = args.first().expect("imports <dir> <fragment>");
    let fragment = args.get(1).expect("fragment").clone();
    with_program(dir, |_root, program, _checker, _| {
        let mut resolved: BTreeMap<String, usize> = BTreeMap::new();
        let mut unresolved: BTreeMap<String, usize> = BTreeMap::new();
        let mut files = 0usize;
        for &file in program.get_source_files() {
            let name = file.file_name();
            if !name.contains(&fragment) || !is_project_census_file(program, file) {
                continue;
            }
            files += 1;
            for &spec in file.imports() {
                let text = spec.text();
                let package = if text.starts_with('.') || text.starts_with('/') {
                    "(relative)".to_string()
                } else if let Some(rest) = text.strip_prefix("node:") {
                    format!("node:{}", rest.split('/').next().unwrap_or(""))
                } else {
                    let mut parts = text.split('/');
                    let first = parts.next().unwrap_or("");
                    if first.starts_with('@') {
                        format!("{first}/{}", parts.next().unwrap_or(""))
                    } else {
                        first.to_string()
                    }
                };
                let ok = program
                    .get_resolved_module_from_module_specifier(file, spec)
                    .is_some_and(|r| r.is_resolved());
                *(if ok { &mut resolved } else { &mut unresolved })
                    .entry(package)
                    .or_default() += 1;
            }
        }
        let top = |m: &BTreeMap<String, usize>| {
            let mut v: Vec<_> = m.iter().collect();
            v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
            v.into_iter()
                .take(20)
                .map(|(k, n)| format!("  {n:5} {k}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        println!(
            "files: {files}; imports resolved: {}; not resolved: {}",
            resolved.values().sum::<usize>(),
            unresolved.values().sum::<usize>()
        );
        println!("== resolved, top 20 by package\n{}", top(&resolved));
        println!("== not resolved, top 20 by package\n{}", top(&unresolved));
    });
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("census") => census(&args[1..]),
        Some("resolve") => resolve(&args[1..]),
        Some("imports") => imports(&args[1..]),
        Some("keys") => keys::keys(&args[1..]),
        Some("ground") => ground::ground(&args[1..]),
        _ => eprintln!("usage: s0-stubs census <dir> [--out file] | resolve <dir> <list>"),
    }
}
