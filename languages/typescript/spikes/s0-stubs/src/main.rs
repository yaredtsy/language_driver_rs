//! S0 spikes of the stubs plan (docs/03-typescript/14-stubs/04-s0-measure-and-spikes.md §3, §4). Throwaway.
//!
//! usage:
//!   s0-stubs census <dir> [--out <file>]
//!   s0-stubs resolve <dir> <list>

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

/// The calls in the callee's spine: for `f(a)(b)` the depth is 1 and the base declaration is the one of `f(a)`; for `f(a)` it is 0 and `f`'s.
fn spine_depth(checker: &mut Checker, site: P<Node>) -> (u32, Option<P<Node>>) {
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

fn census(args: &[String]) {
    let dir = args.first().expect("census <dir> [--out file]");
    let out = args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1));
    with_program(dir, |root, program, checker, _| {
        let t = Instant::now();
        let mut lines = String::new();
        let mut agg: BTreeMap<Key, Agg> = BTreeMap::new();
        let mut counters = Counters::default();
        let mut class_sites: BTreeMap<Class, usize> = BTreeMap::new();
        let (mut fn_sites, mut cm_sites, mut external_sites) = (0usize, 0usize, 0usize);
        let mut no_decl_list: BTreeMap<String, usize> = BTreeMap::new();
        scan_sites(
            root,
            program,
            checker,
            |_, seen| match seen {
                Seen::NoDeclaration { site, callee } => {
                    let _ = writeln!(lines, "no-declaration\t{site}\t{callee}");
                    *no_decl_list.entry(callee).or_default() += 1;
                }
                Seen::Outside(s) => {
                    let flag_text: String = FLAGS
                        .iter()
                        .zip(s.flags)
                        .filter(|(_, on)| *on)
                        .map(|(c, _)| *c)
                        .collect();
                    let _ = writeln!(
                        lines,
                        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                        s.site,
                        s.callee,
                        s.package,
                        s.file,
                        s.name,
                        s.depth,
                        s.class.label(),
                        flag_text
                    );
                    external_sites += 1;
                    *class_sites.entry(s.class).or_default() += 1;
                    if s.flags[0] || s.flags[1] {
                        fn_sites += 1;
                    }
                    if s.flags[4] || s.flags[5] {
                        cm_sites += 1;
                    }
                    let a = agg.entry((s.package, s.file, s.name, s.depth)).or_default();
                    a.sites += 1;
                    a.classes.insert(s.class);
                    for (i, on) in s.flags.iter().enumerate() {
                        if *on {
                            a.flags[i] += 1;
                        }
                    }
                }
            },
            &mut counters,
        );
        let mut summary = String::new();
        let mut rows: Vec<(&Key, &Agg)> = agg.iter().collect();
        rows.sort_by(|a, b| b.1.sites.cmp(&a.1.sites).then_with(|| a.0.cmp(b.0)));
        let _ = writeln!(
            summary,
            "== summary: sites | package | file | name | depth | class | flags"
        );
        for (k, a) in &rows {
            let classes = a
                .classes
                .iter()
                .map(|c| c.label())
                .collect::<Vec<_>>()
                .join("/");
            let _ = writeln!(
                summary,
                "{} | {} | {} | {} | {} | {} | {}",
                a.sites,
                k.0,
                k.1,
                k.2,
                k.3,
                classes,
                flag_string(&a.flags)
            );
        }
        let mut per_package: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        for (k, a) in &rows {
            let e = per_package.entry(k.0.as_str()).or_default();
            e.0 += a.sites;
            e.1 += 1;
        }
        let mut pk: Vec<_> = per_package.into_iter().collect();
        pk.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(b.0)));
        let _ = writeln!(summary, "\n== per package: package | sites | declarations");
        for (p, (s, d)) in pk {
            let _ = writeln!(summary, "{p} | {s} | {d}");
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
        let mut nd: Vec<_> = no_decl_list.into_iter().collect();
        nd.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let _ = writeln!(summary, "\n== no-declaration by callee text (top 20)");
        for (c, n) in nd.iter().take(20) {
            let _ = writeln!(summary, "{n} | {c}");
        }
        let _ = writeln!(
            summary,
            "\ncensus time: {:?}; signature + climb alone {:?} ({:?} a site)",
            t.elapsed(),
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

fn resolve(args: &[String]) {
    let dir = args.first().expect("resolve <dir> <list>");
    let list = std::fs::read_to_string(args.get(1).expect("list")).expect("list file");
    with_program(dir, |root, program, checker, host| {
        let options = program.options();
        let args = args.to_vec();
        // every specifier written in a file of the program, to its file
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
        // the sites outside the project: (terminal, depth) -> count
        let mut counters = Counters::default();
        let mut by_decl: HashMap<(P<Node>, u32), usize> = HashMap::new();
        let mut by_syn: HashMap<(P<Node>, u32), usize> = HashMap::new();
        let t_scan = Instant::now();
        scan_sites(
            root,
            program,
            checker,
            |_, seen| {
                if let Seen::Outside(s) = seen {
                    *by_decl.entry((s.terminal, s.depth)).or_default() += 1;
                    if let Some(b) = s.base_decl {
                        *by_syn.entry((b, s.syn_depth)).or_default() += 1;
                    }
                }
            },
            &mut counters,
        );
        eprintln!(
            "scan of sites: {:?} ({} sites); signature + climb alone: {:?} in all, {:?} a site",
            t_scan.elapsed(),
            counters.sites,
            counters.lookup,
            counters.lookup / counters.sites.max(1) as u32
        );

        let mut matched: HashSet<(P<Node>, u32)> = HashSet::new();
        let mut matched_sig: HashSet<(P<Node>, u32)> = HashSet::new();
        let t_list = Instant::now();
        let mut pairs = 0usize;
        let mut lookups = 0usize;
        let mut lookup_time = Duration::ZERO;
        for line in list.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            pairs += 1;
            let (module, name) = line.split_once(' ').expect("module name");
            let mut base = name.trim();
            let mut depth = 0u32;
            while let Some(b) = base.strip_suffix("()") {
                base = b;
                depth += 1;
            }
            println!("== {module} {name}");
            let path: Vec<&str> = base.split('.').collect();
            let symbols: Vec<P<Symbol>> =
                match find_module(program, host, options.clone(), &containing, module, &seen) {
                    Module::Idle(why) => {
                        println!("   idle ({why})");
                        continue;
                    }
                    Module::Bundled => {
                        println!("   module: the bundled libraries");
                        let Some(global) =
                            checker.get_global_symbol_exported(path[0], SymbolFlags::All, None)
                        else {
                            println!("   broken (no global `{}`)", path[0]);
                            continue;
                        };
                        walk(checker, vec![global], &path)
                    }
                    Module::File(file, how) => {
                        println!("   module: {how}");
                        let Some(module_symbol) = file.symbol() else {
                            println!("   idle (the file is not a module)");
                            continue;
                        };
                        let mut exports = checker.get_exports_of_module_exported(module_symbol);
                        // `export = X`: the exports are the ones of X
                        if let Some(eq) = exports.iter().find(|s| s.name() == "export=").copied() {
                            let target = resolve_alias(checker, eq);
                            exports = checker.get_exports_of_module_exported(target);
                            let t_members = target.members();
                            if let Some(table) = t_members {
                                let _ = table;
                            }
                        }
                        walk(checker, exports, &path)
                    }
                };
            let mut decls: Vec<P<Node>> = symbols
                .iter()
                .flat_map(|s| s.declarations().iter().copied())
                .collect();
            decls.sort_by_key(|d| (file_of(*d).file_name().to_string(), d.pos().source_offset()));
            decls.dedup();
            if decls.is_empty() {
                println!("   broken (the module is there and `{base}` is not)");
                continue;
            }
            let mut sites = 0usize;
            let mut sig_sites = 0usize;
            let sig_decls: HashSet<P<Node>> = symbols
                .iter()
                .flat_map(|sym| signature_declarations(checker, *sym))
                .collect();
            let mut sig_sorted: Vec<_> = sig_decls.iter().copied().collect();
            sig_sorted
                .sort_by_key(|d| (file_of(*d).file_name().to_string(), d.pos().source_offset()));
            for d in &sig_sorted {
                if let Some(n) = by_syn.get(&(*d, depth)) {
                    sig_sites += n;
                    matched_sig.insert((*d, depth));
                }
            }
            for d in &decls {
                println!("   declaration: {}", kind_line(*d));
                let t = Instant::now();
                // a declaration is matched at the depth the name says; a variable of function type is its own terminal
                if let Some(n) = by_decl.get(&(*d, depth)) {
                    sites += n;
                    matched.insert((*d, depth));
                }
                lookup_time += t.elapsed();
                lookups += 1;
            }
            println!(
                "   sites matched: {sites} by the climb; {sig_sites} by the signatures of the type ({} signature declarations: {})",
                sig_sorted.len(),
                sig_sorted
                    .iter()
                    .map(|d| kind_line(*d))
                    .collect::<Vec<_>>()
                    .join("; ")
            );
        }
        let list_time = t_list.elapsed();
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
        let unmatched: usize = by_decl
            .iter()
            .filter(|(k, _)| !matched.contains(*k))
            .map(|(_, n)| n)
            .sum();
        let unmatched_sig: usize = by_syn
            .iter()
            .filter(|(k, _)| !matched_sig.contains(*k))
            .map(|(_, n)| n)
            .sum();
        println!(
            "\nsites outside the project that match no pair of the list: {unmatched} by the climb, {unmatched_sig} by the signatures"
        );
        eprintln!(
            "time: {pairs} pairs in {list_time:?}; {lookups} declaration lookups in {lookup_time:?}"
        );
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
        _ => eprintln!("usage: s0-stubs census <dir> [--out file] | resolve <dir> <list>"),
    }
}
