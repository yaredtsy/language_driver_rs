//! Spike 4 of the stubs plan (docs/03-typescript/14-stubs/04-s0-measure-and-spikes.md §6): where is a key bound, and what is `yield* Key`.
//!
//!   s0-stubs keys <dir>
//!   s0-stubs keys --probe <dir>

use super::*;
use tsrs_checker::Type;

/// The callees whose `row-by-name` name binds a value to a key.
const BINDS: [&str; 9] = [
    "Layer.effect",
    "Layer.succeed",
    "Layer.sync",
    "Layer.scoped",
    "Layer.mock",
    "Layer.effectContext",
    "Effect.provideService",
    "Context.make",
    "Context.add",
];

struct Key {
    kind: char,
    extends: String,
    label: String,
    file: String,
    uses: Vec<UseLine>,
}

struct UseLine {
    file: String,
    own: bool,
    test: bool,
    callee: String,
    shape: &'static str,
    bind: bool,
}

pub(crate) fn is_project_file(program: &Program, file: P<tsrs_ast::SourceFile>) -> bool {
    let name = file.file_name();
    !(name.contains("/node_modules/")
        || program.is_source_file_default_library(file.path())
        || name.starts_with("bundled:")
        || name.ends_with(".d.ts")
        || name.ends_with(".d.mts")
        || name.ends_with(".d.cts"))
}

pub(crate) fn rel_name(root: &str, node: P<Node>) -> String {
    let file = file_of(node);
    let name = file.file_name();
    name.strip_prefix(root)
        .map_or(name, |r| r.trim_start_matches('/'))
        .to_string()
}

pub(crate) fn extends_expr(class: P<Node>) -> Option<P<Node>> {
    let clauses = class.as_class_declaration().heritage_clauses()?;
    for hc in clauses.nodes() {
        let h = hc.as_heritage_clause();
        if h.token() == Kind::ExtendsKeyword {
            return h.types().nodes().first()?.expression();
        }
    }
    None
}

/// What a name written at `n` stands for, as a canonical symbol.
pub(crate) fn canon_of_name(checker: &mut Checker, n: P<Node>) -> Option<P<Symbol>> {
    let s = symbol_of_name(checker, n)?;
    Some(canon(checker, s))
}

/// The shape of a value, one of the seven of the plan plus `none`.
fn shape_of(
    ctx: &Ctx,
    namer: &mut Namer,
    checker: &mut Checker,
    v: Option<P<Node>>,
) -> &'static str {
    let Some(v) = v else { return "none" };
    let v = strip_expr(v);
    match v.kind() {
        Kind::Identifier | Kind::PropertyAccessExpression => {
            let name = if v.kind() == Kind::Identifier {
                v
            } else {
                v.as_property_access_expression().name()
            };
            let Some(sym) = canon_of_name(checker, name) else {
                return "other";
            };
            let wrapped = sym.declarations().iter().any(|d| {
                d.kind() == Kind::VariableDeclaration
                    && d.initializer()
                        .map(strip_expr)
                        .is_some_and(|i| i.kind() == Kind::CallExpression)
            });
            if !wrapped {
                return "other";
            }
            let inits: Vec<P<Node>> = sym
                .declarations()
                .iter()
                .filter(|d| d.kind() == Kind::VariableDeclaration)
                .filter_map(|d| d.initializer().map(strip_expr))
                .filter(|i| i.kind() == Kind::CallExpression)
                .collect();
            if inits
                .iter()
                .any(|i| namer.by_name(ctx, checker, *i).external())
            {
                "wrapped-def name"
            } else {
                "other"
            }
        }
        Kind::CallExpression => {
            let callee = strip_expr(v.expression().expect("a call has a callee"));
            if callee.kind() == Kind::PropertyAccessExpression
                && callee.as_property_access_expression().name().text() == "pipe"
            {
                "chain"
            } else if namer.by_name(ctx, checker, v).external() {
                "call in place"
            } else {
                "project call"
            }
        }
        Kind::ObjectLiteralExpression => "object literal",
        Kind::ArrowFunction | Kind::FunctionExpression => "function in place",
        _ => "other",
    }
}

/// The key a `this` stands for, when it is inside a `static` member of a key class.
fn static_class_key(
    checker: &mut Checker,
    this: P<Node>,
    key_of: &HashMap<P<Symbol>, usize>,
) -> Option<usize> {
    let mut cur = this.parent();
    while let Some(p) = cur {
        match p.kind() {
            Kind::FunctionDeclaration | Kind::FunctionExpression => return None,
            Kind::MethodDeclaration
            | Kind::PropertyDeclaration
            | Kind::GetAccessor
            | Kind::SetAccessor
            | Kind::Constructor
            | Kind::ClassStaticBlockDeclaration => {
                if !tsrs_ast::is_static(p) {
                    return None;
                }
                let class = p.parent()?;
                let sym = checker.get_symbol_of_declaration_exported(class)?;
                let sym = canon(checker, sym);
                return key_of.get(&sym).copied();
            }
            Kind::ClassDeclaration | Kind::ClassExpression => return None,
            _ => {}
        }
        cur = p.parent();
    }
    None
}

pub(crate) fn key_of_expr(
    checker: &mut Checker,
    e: P<Node>,
    key_of: &HashMap<P<Symbol>, usize>,
) -> Option<usize> {
    let e = strip_expr(e);
    match e.kind() {
        Kind::Identifier => key_of.get(&canon_of_name(checker, e)?).copied(),
        Kind::PropertyAccessExpression => {
            let name = e.as_property_access_expression().name();
            key_of.get(&canon_of_name(checker, name)?).copied()
        }
        Kind::ThisKeyword => static_class_key(checker, e, key_of),
        _ => None,
    }
}

/// A spelling `effect/Layer effect` also reads as the namespace path `Layer.effect` (the package root `effect` is not in the row index on this corpus).
fn bind_name(spelling: &str) -> Option<&'static str> {
    let (module, path) = spelling.split_once(' ')?;
    let as_namespace = module
        .rsplit_once('/')
        .map(|(_, last)| format!("{last}.{path}"));
    BINDS
        .iter()
        .find(|b| **b == path || as_namespace.as_deref() == Some(**b))
        .copied()
}

/// The namespace form of a spelling: `effect/Context Service` -> `Context.Service`; the shortest of a callee's spellings stands for it.
fn short_name(bn: &ByName) -> String {
    let mut best: Option<String> = None;
    for sp in &bn.spellings {
        let Some((module, path)) = sp.split_once(' ') else {
            continue;
        };
        let n = match module.rsplit_once('/') {
            Some((_, last)) if !path.contains('.') => format!("{last}.{path}"),
            _ => path.to_string(),
        };
        if best
            .as_ref()
            .is_none_or(|b| n.len() < b.len() || (n.len() == b.len() && n < *b))
        {
            best = Some(n);
        }
    }
    best.unwrap_or_else(|| "-".into())
}

pub(crate) fn callee_label(bn: &ByName, site: P<Node>) -> (String, bool) {
    for sp in &bn.spellings {
        if let Some(b) = bind_name(sp) {
            return (b.to_string(), true);
        }
    }
    if bn.spellings.is_empty() && !bn.local {
        return (format!("-({})", callee_text(site)), false);
    }
    (bn.text(), false)
}

fn count_lines(title: &str, counts: &BTreeMap<String, usize>, out: &mut String) {
    let mut v: Vec<_> = counts.iter().collect();
    v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let _ = writeln!(out, "{title}");
    for (k, n) in v {
        let _ = writeln!(out, "  {n:5} {k}");
    }
}

pub fn keys(args: &[String]) {
    if args.iter().any(|a| a == "--members") {
        return crate::members::members(args);
    }
    let probe_flag = args.iter().any(|a| a == "--probe");
    let dir = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .expect("keys [--probe] <dir>");
    with_program(dir, |root, program, checker, host| {
        let t = Instant::now();
        let ctx = make_ctx(root, program, host);
        let mut sig_index: HashMap<P<Node>, BTreeSet<String>> = HashMap::new();
        let mut names: HashMap<P<Symbol>, BTreeSet<String>> = HashMap::new();
        build_row_index(&ctx, checker, &mut sig_index, &mut names);
        let mut namer = Namer::new(names);
        eprintln!("row index: {:?}", t.elapsed());
        let files: Vec<P<tsrs_ast::SourceFile>> = program
            .get_source_files()
            .iter()
            .copied()
            .filter(|f| is_project_file(program, *f))
            .collect();
        if probe_flag {
            probe(root, &ctx, checker, &mut namer, &sig_index, &files);
            return;
        }

        // ---- candidates
        let mut keys: Vec<Key> = Vec::new();
        let mut key_of: HashMap<P<Symbol>, usize> = HashMap::new();
        let mut key_class: Vec<Option<P<Node>>> = Vec::new();
        let mut b_candidates = 0usize;
        let mut pending_b: Vec<(P<Symbol>, String, String)> = Vec::new();
        for &file in &files {
            if is_test_path(file.file_name()) {
                continue;
            }
            let mut classes = Vec::new();
            for_each_node(file.as_node(), &mut |n| {
                if n.kind() == Kind::ClassDeclaration {
                    classes.push(n);
                }
            });
            for c in classes {
                let Some(e) = extends_expr(c).map(strip_expr) else {
                    continue;
                };
                if e.kind() != Kind::CallExpression {
                    continue;
                }
                let ebn = namer.by_name(&ctx, checker, e);
                if !ebn.external() {
                    continue;
                }
                let extends = short_name(&ebn);
                let Some(sym) = checker.get_symbol_of_declaration_exported(c) else {
                    continue;
                };
                let sym = canon(checker, sym);
                let text = file.text();
                let label = format!(
                    "{}:{} {}",
                    rel_name(root, c),
                    line_of(text, start_of(text, c)),
                    name_text(c).unwrap_or_else(|| "?".into())
                );
                key_of.insert(sym, keys.len());
                keys.push(Key {
                    kind: 'a',
                    extends,
                    label,
                    file: rel_name(root, c),
                    uses: Vec::new(),
                });
                key_class.push(Some(c));
            }
            for &st in file.statements().nodes() {
                if st.kind() != Kind::VariableStatement {
                    continue;
                }
                let list = st.as_variable_statement().declaration_list();
                if !tsrs_ast::is_var_const(list) {
                    continue;
                }
                for &d in list.as_variable_declaration_list().declarations().nodes() {
                    let Some(init) = d.initializer().map(strip_expr) else {
                        continue;
                    };
                    if init.kind() != Kind::CallExpression
                        || d.name().is_none_or(|n| n.kind() != Kind::Identifier)
                    {
                        continue;
                    }
                    if !namer.by_name(&ctx, checker, init).external() {
                        continue;
                    }
                    let Some(sym) = checker.get_symbol_of_declaration_exported(d) else {
                        continue;
                    };
                    b_candidates += 1;
                    let sym = canon(checker, sym);
                    let text = file.text();
                    pending_b.push((
                        sym,
                        format!(
                            "{}:{} {}",
                            rel_name(root, d),
                            line_of(text, start_of(text, d)),
                            name_text(d).unwrap_or_else(|| "?".into())
                        ),
                        rel_name(root, d),
                    ));
                }
            }
        }
        // (b) keys are added now but dropped later when they have no use; they get their index after the (a) keys
        let a_count = keys.len();
        for (sym, label, file) in pending_b {
            if key_of.contains_key(&sym) {
                continue;
            }
            key_of.insert(sym, keys.len());
            keys.push(Key {
                kind: 'b',
                extends: String::new(),
                label,
                file,
                uses: Vec::new(),
            });
            key_class.push(None);
        }

        // ---- uses, in every project file
        let mut all_files: Vec<(P<tsrs_ast::SourceFile>, Vec<P<Node>>)> = Vec::new();
        for &file in &files {
            let mut nodes = Vec::new();
            for_each_node(file.as_node(), &mut |n| {
                if matches!(
                    n.kind(),
                    Kind::CallExpression
                        | Kind::NewExpression
                        | Kind::YieldExpression
                        | Kind::JsxOpeningElement
                        | Kind::JsxSelfClosingElement
                ) {
                    nodes.push(n);
                }
            });
            all_files.push((file, nodes));
        }
        for (file, nodes) in &all_files {
            let test = is_test_path(file.file_name());
            let fname = rel_name(root, file.as_node());
            for &n in nodes {
                match n.kind() {
                    Kind::CallExpression | Kind::NewExpression => {
                        let args = n.arguments();
                        let hits: Vec<(usize, usize)> = args
                            .iter()
                            .enumerate()
                            .filter_map(|(i, a)| key_of_expr(checker, *a, &key_of).map(|k| (i, k)))
                            .collect();
                        if hits.is_empty() {
                            continue;
                        }
                        let bn = namer.by_name(&ctx, checker, n);
                        if !bn.external() {
                            continue;
                        }
                        let (callee, bind) = callee_label(&bn, n);
                        for (i, k) in hits {
                            let value = if let Some(v) = args.get(i + 1) {
                                Some(*v)
                            } else if args.len() == 1
                                && let Some(p) = n.parent().map(|p| strip_up(p, n))
                                && p.kind() == Kind::CallExpression
                                && p.expression().map(strip_expr) == Some(n)
                            {
                                p.arguments().first().copied()
                            } else {
                                None
                            };
                            let shape = shape_of(&ctx, &mut namer, checker, value);
                            {
                                let kf = keys[k].file.clone();
                                keys[k].uses.push(UseLine {
                                    file: fname.clone(),
                                    own: fname == kf,
                                    test,
                                    callee: callee.clone(),
                                    shape,
                                    bind,
                                });
                            }
                        }
                    }
                    Kind::YieldExpression => {
                        if n.as_yield_expression().asterisk_token().is_none() {
                            continue;
                        }
                        let Some(e) = n.expression() else { continue };
                        if let Some(k) = key_of_expr(checker, e, &key_of) {
                            {
                                let kf = keys[k].file.clone();
                                keys[k].uses.push(UseLine {
                                    file: fname.clone(),
                                    own: fname == kf,
                                    test,
                                    callee: "yield*".into(),
                                    shape: "none",
                                    bind: false,
                                });
                            }
                        }
                    }
                    _ => {
                        let tag = strip_expr(n.tag_name());
                        let (head, member) = if tag.kind() == Kind::PropertyAccessExpression {
                            (
                                strip_expr(tag.expression().expect("access has an expression")),
                                Some(tag.as_property_access_expression().name().text()),
                            )
                        } else {
                            (tag, None)
                        };
                        if head.kind() != Kind::Identifier {
                            continue;
                        }
                        let Some(k) =
                            canon_of_name(checker, head).and_then(|s| key_of.get(&s).copied())
                        else {
                            continue;
                        };
                        let value = n
                            .attributes()
                            .map(|a| a.properties())
                            .unwrap_or(&[])
                            .iter()
                            .find(|p| {
                                p.kind() == Kind::JsxAttribute
                                    && p.name().is_some_and(|x| x.text() == "value")
                            })
                            .and_then(|p| p.initializer())
                            .and_then(|i| {
                                if i.kind() == Kind::JsxExpression {
                                    i.expression()
                                } else {
                                    None
                                }
                            });
                        let shape = shape_of(&ctx, &mut namer, checker, value);
                        {
                            let kf = keys[k].file.clone();
                            keys[k].uses.push(UseLine {
                                file: fname.clone(),
                                own: fname == kf,
                                test,
                                callee: format!("jsx:{}", squash(&text_of(file.text(), tag), 60)),
                                shape,
                                bind: member == Some("Provider"),
                            });
                        }
                    }
                }
            }
        }
        // the key's own `extends` call: an object with a member named `make`
        for (k, class) in key_class.iter().enumerate() {
            let Some(class) = class else { continue };
            let mut cur = extends_expr(*class).map(strip_expr);
            while let Some(e) = cur {
                if e.kind() != Kind::CallExpression {
                    break;
                }
                for a in e.arguments() {
                    let a = strip_expr(*a);
                    if a.kind() != Kind::ObjectLiteralExpression {
                        continue;
                    }
                    for p in a.properties() {
                        let named_make = p.name().is_some_and(|x| x.text() == "make");
                        if !named_make {
                            continue;
                        }
                        let value = match p.kind() {
                            Kind::PropertyAssignment => p.initializer(),
                            Kind::ShorthandPropertyAssignment => p.name(),
                            Kind::MethodDeclaration => Some(*p),
                            _ => None,
                        };
                        let shape = if p.kind() == Kind::MethodDeclaration {
                            "function in place"
                        } else {
                            shape_of(&ctx, &mut namer, checker, value)
                        };
                        {
                            let kf = keys[k].file.clone();
                            keys[k].uses.push(UseLine {
                                file: kf.clone(),
                                own: true,
                                test: false,
                                callee: "make-option".into(),
                                shape,
                                bind: true,
                            });
                        }
                    }
                }
                cur = e.expression().map(strip_expr);
            }
        }

        // ---- print
        let mut lines: Vec<String> = Vec::new();
        let mut b_unused = 0usize;
        for key in &keys {
            if key.kind == 'b' && key.uses.is_empty() {
                b_unused += 1;
                continue;
            }
            for u in &key.uses {
                lines.push(format!(
                    "use\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    key.label,
                    u.file,
                    if u.own { "own" } else { "other" },
                    if u.test { "test" } else { "-" },
                    u.callee,
                    u.shape,
                    if u.bind { "bind" } else { "read" }
                ));
            }
            if key.uses.is_empty() {
                lines.push(format!("key-without-use\t{}", key.label));
            }
            let n =
                |f: &dyn Fn(&UseLine) -> bool| key.uses.iter().filter(|u| u.bind && f(u)).count();
            lines.push(format!(
                "key\t{}\t{}\t{}\tbind own {}\tbind other-file {}\tbind in test {}",
                key.label,
                key.kind,
                key.extends,
                n(&|u| u.own && !u.test),
                n(&|u| !u.own && !u.test),
                n(&|u| u.test)
            ));
        }
        lines.sort();
        for l in &lines {
            println!("{l}");
        }
        let mut out = String::new();
        let _ = writeln!(out, "\n== summary: {dir}");
        let printed_b = keys
            .iter()
            .filter(|k| k.kind == 'b' && !k.uses.is_empty())
            .count();
        let _ = writeln!(
            out,
            "keys (a) (class extending a call that resolves outside the project): {a_count}"
        );
        let _ = writeln!(
            out,
            "keys (b) (top-level const initialised by such a call): {b_candidates} candidates, {printed_b} with at least one use, {b_unused} with none"
        );
        for (title, kind) in [
            ("(a)", Some('a')),
            ("(b) with a use", Some('b')),
            ("(a)+(b)", None),
        ] {
            let sel: Vec<&Key> = keys
                .iter()
                .filter(|k| {
                    kind.is_none_or(|c| k.kind == c) && (k.kind == 'a' || !k.uses.is_empty())
                })
                .collect();
            let own = sel
                .iter()
                .filter(|k| k.uses.iter().any(|u| u.bind && u.own))
                .count();
            let elsewhere = sel
                .iter()
                .filter(|k| {
                    !k.uses.iter().any(|u| u.bind && u.own) && k.uses.iter().any(|u| u.bind)
                })
                .count();
            let none = sel
                .iter()
                .filter(|k| !k.uses.iter().any(|u| u.bind))
                .count();
            let test = sel
                .iter()
                .filter(|k| k.uses.iter().any(|u| u.bind && u.test))
                .count();
            let _ = writeln!(
                out,
                "keys {title}: {} | bind in own file {own} | bind only elsewhere {elsewhere} | no bind {none} | bind in a test file {test}",
                sel.len()
            );
        }
        let mut groups: BTreeMap<&str, Vec<&Key>> = BTreeMap::new();
        for k in keys.iter().filter(|k| k.kind == 'a') {
            groups.entry(k.extends.as_str()).or_default().push(k);
        }
        let mut gv: Vec<_> = groups.into_iter().collect();
        gv.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));
        let _ = writeln!(
            out,
            "keys (a) by the callee of the extends expression (top 15): keys | bind in own file | bind only elsewhere | no bind | bind in a test file"
        );
        for (name, ks) in gv.iter().take(15) {
            let own = ks
                .iter()
                .filter(|k| k.uses.iter().any(|u| u.bind && u.own))
                .count();
            let other = ks
                .iter()
                .filter(|k| {
                    !k.uses.iter().any(|u| u.bind && u.own) && k.uses.iter().any(|u| u.bind)
                })
                .count();
            let none = ks.iter().filter(|k| !k.uses.iter().any(|u| u.bind)).count();
            let test = ks
                .iter()
                .filter(|k| k.uses.iter().any(|u| u.bind && u.test))
                .count();
            let _ = writeln!(
                out,
                "  {name}: {} | {own} | {other} | {none} | {test}",
                ks.len()
            );
        }
        let mut by_callee: BTreeMap<String, usize> = BTreeMap::new();
        let mut by_shape: BTreeMap<String, usize> = BTreeMap::new();
        let mut reads: BTreeMap<String, usize> = BTreeMap::new();
        let mut other_calls: BTreeMap<String, usize> = BTreeMap::new();
        for key in keys.iter().filter(|k| k.kind == 'a' || !k.uses.is_empty()) {
            for u in &key.uses {
                if u.bind {
                    *by_callee.entry(u.callee.clone()).or_default() += 1;
                    *by_shape.entry(u.shape.to_string()).or_default() += 1;
                } else {
                    *reads.entry(u.callee.clone()).or_default() += 1;
                    if u.callee != "yield*" && !u.callee.starts_with("jsx:") {
                        *other_calls.entry(u.callee.clone()).or_default() += 1;
                    }
                }
            }
        }
        count_lines("binds by callee:", &by_callee, &mut out);
        count_lines("binds by shape of the value:", &by_shape, &mut out);
        count_lines(
            "reads (yield*, jsx, and calls not in the bind list) by callee:",
            &reads,
            &mut out,
        );
        count_lines(
            "callees seen with a key argument that are not in the bind list (check the list against this):",
            &other_calls,
            &mut out,
        );
        let _ = writeln!(out, "time: {:?}", t.elapsed());
        println!("{out}");
    });
}

/// The node a parenthesised or cast expression stands for, going up from `inner`: the outermost wrapper.
pub(crate) fn strip_up(parent: P<Node>, inner: P<Node>) -> P<Node> {
    let mut cur = inner;
    let mut up = Some(parent);
    while let Some(p) = up {
        if matches!(
            p.kind(),
            Kind::ParenthesizedExpression
                | Kind::NonNullExpression
                | Kind::AsExpression
                | Kind::SatisfiesExpression
        ) {
            cur = p;
            up = p.parent();
        } else {
            return p;
        }
    }
    cur
}

// ---------------------------------------------------------------------------------------------------- spike 4 B

fn container_of(d: P<Node>) -> Option<P<Node>> {
    let mut cur = d.parent();
    while let Some(p) = cur {
        if matches!(
            p.kind(),
            Kind::InterfaceDeclaration
                | Kind::ClassDeclaration
                | Kind::ClassExpression
                | Kind::TypeLiteral
        ) {
            return Some(p);
        }
        cur = p.parent();
    }
    None
}

fn spelled(ctx: &Ctx, namer: &Namer, checker: &mut Checker, container: P<Node>) -> String {
    let Some(sym) = checker.get_symbol_of_declaration_exported(container) else {
        return "- (no symbol)".into();
    };
    let sym = canon(checker, sym);
    let mut parts: Vec<String> = Vec::new();
    if let Some(n) = namer.names.get(&sym) {
        parts.extend(n.iter().cloned());
    }
    if package_of(ctx.program, file_of(container)).as_deref() == Some(BUNDLED) {
        parts.push(format!(
            "{BUNDLED} {}",
            climb(container).map_or("?".into(), |c| c.name)
        ));
    }
    if parts.is_empty() {
        "-".into()
    } else {
        parts.join(",")
    }
}

fn probe(
    root: &str,
    ctx: &Ctx,
    checker: &mut Checker,
    namer: &mut Namer,
    sig_index: &HashMap<P<Node>, BTreeSet<String>>,
    files: &[P<tsrs_ast::SourceFile>],
) {
    let wanted = ["Analytics", "identity", "readFile(\"/state/id\")"];
    let mut operands: Vec<(String, P<Node>)> = Vec::new();
    let mut of_calls: Vec<P<Node>> = Vec::new();
    for &file in files {
        let mut nodes = Vec::new();
        for_each_node(file.as_node(), &mut |n| nodes.push(n));
        for n in nodes {
            match n.kind() {
                Kind::YieldExpression if n.as_yield_expression().asterisk_token().is_some() => {
                    if let Some(e) = n.expression() {
                        let t = squash(&text_of(file.text(), e), 60);
                        if wanted.contains(&t.as_str()) {
                            operands.push((format!("{} yield* {t}", site_of(root, n)), e));
                        }
                    }
                }
                Kind::CallExpression if callee_text(n) == "Analytics.of" => of_calls.push(n),
                _ => {}
            }
        }
    }
    let mut containers: Vec<(String, P<Symbol>, P<Type>)> = Vec::new();
    let mut operand_types: Vec<(String, P<Type>)> = Vec::new();
    for (label, e) in &operands {
        println!("== {label}");
        let t = checker.get_type_at_location(*e);
        println!("   operand type: {}", checker.type_to_string_exported(t));
        operand_types.push((label.clone(), t));
        let apparent = checker.get_apparent_type_exported(t);
        let props: Vec<P<Symbol>> = checker
            .get_properties_of_type_exported(apparent)
            .iter()
            .copied()
            .filter(|s| s.name().contains("iterator"))
            .collect();
        if props.is_empty() {
            println!("   no member with `iterator` in its name on the apparent type");
        }
        for s in props {
            println!("   member `{}`", s.name());
            for d in s.declarations() {
                let container = container_of(*d);
                let cname = container
                    .and_then(name_text)
                    .unwrap_or_else(|| "(none)".into());
                println!(
                    "   declared at {} in {} `{cname}`",
                    kind_line(*d),
                    container.map_or("-".to_string(), |c| format!("{:?}", c.kind()))
                );
                let Some(c) = container else { continue };
                println!(
                    "   container row-by-name spelling: {}",
                    spelled(ctx, namer, checker, c)
                );
                let Some(csym) = checker.get_symbol_of_declaration_exported(c) else {
                    continue;
                };
                let csym = canon(checker, csym);
                if !csym
                    .flags()
                    .intersects(SymbolFlags::Class | SymbolFlags::Interface)
                {
                    continue;
                }
                let declared = checker.get_declared_type_of_symbol_exported(csym);
                println!(
                    "   container declared type: {}",
                    checker.type_to_string_exported(declared)
                );
                let level1: Vec<P<Type>> = checker.get_base_types_exported(declared).to_vec();
                for b in &level1 {
                    println!("   base (1): {}", checker.type_to_string_exported(*b));
                    let level2: Vec<P<Type>> = checker.get_base_types_exported(*b).to_vec();
                    for b2 in level2 {
                        println!("      base (2): {}", checker.type_to_string_exported(b2));
                    }
                }
                if !containers.iter().any(|(_, s, _)| *s == csym) {
                    containers.push((format!("{cname} ({})", kind_line(*d)), csym, declared));
                }
            }
        }
    }
    println!(
        "\n== lineage of each operand type (the class's base constructor type for `typeof Class`), three levels of base types"
    );
    for (olabel, ot) in &operand_types {
        let mut start = *ot;
        if let Some(sym) = ot.symbol()
            && sym.flags().intersects(SymbolFlags::Class)
            && checker.type_to_string_exported(*ot).starts_with("typeof ")
        {
            let declared = checker.get_declared_type_of_symbol_exported(sym);
            start = checker.get_base_constructor_type_of_class_exported(declared);
            println!(
                "   {olabel}: base constructor type = {}",
                checker.type_to_string_exported(start)
            );
        } else {
            println!(
                "   {olabel}: type = {}",
                checker.type_to_string_exported(start)
            );
        }
        let mut level = vec![start];
        for depth in 1..=3 {
            let mut next = Vec::new();
            for t in &level {
                let target = match t.symbol() {
                    Some(sym)
                        if sym
                            .flags()
                            .intersects(SymbolFlags::Class | SymbolFlags::Interface) =>
                    {
                        checker.get_declared_type_of_symbol_exported(sym)
                    }
                    _ => *t,
                };
                for b in checker.get_base_types_exported(target).to_vec() {
                    let is_container = containers
                        .iter()
                        .any(|(_, c, _)| b.symbol().is_some_and(|s| canon(checker, s) == *c));
                    println!(
                        "      level {depth}: {}{}",
                        checker.type_to_string_exported(b),
                        if is_container {
                            "   <- a container of [Symbol.iterator]"
                        } else {
                            ""
                        }
                    );
                    next.push(b);
                }
            }
            level = next;
        }
        let at_start = start
            .symbol()
            .is_some_and(|s| containers.iter().any(|(_, c, _)| canon(checker, s) == *c));
        println!("      the start type itself is a container: {at_start}");
    }
    println!("\n== is the operand's type assignable to the declared type of each container found");
    for (olabel, ot) in &operand_types {
        for (clabel, _, ct) in &containers {
            let yes = checker.is_type_assignable_to_exported(*ot, *ct);
            println!(
                "   {olabel}  ->  {clabel}: {}",
                if yes { "yes" } else { "no" }
            );
        }
    }
    println!("\n== Analytics.of");
    for n in of_calls {
        let sig = checker.get_resolved_signature_exported(n);
        let decl = sig.declaration();
        println!(
            "   site {}; resolves to {}",
            site_of(root, n),
            decl.map_or("no declaration".to_string(), kind_line)
        );
        let (depth, _) = spine_base(n);
        let row = decl
            .and_then(|d| sig_index.get(&d))
            .map(|s| {
                s.iter()
                    .map(|x| format!("{x}{}", "()".repeat(depth as usize)))
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_else(|| "-".into());
        let bn = namer.by_name(ctx, checker, n);
        println!("   row: {row}");
        println!("   row-by-name: {}", bn.text());
    }
}
