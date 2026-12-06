//! Spike 5 of the stubs plan (docs/03-typescript/14-stubs/04-s0-measure-and-spikes.md §7): of the sites that are open today, where does the
//! callee come from?
//!
//!   s0-stubs ground <dir>

use super::*;
use crate::keys::{callee_label, canon_of_name, extends_expr, is_project_file, key_of_expr};

/// What the checker's resolved signature of a site is.
pub(crate) enum Judged {
    Resolved(&'static str),
    Open(String),
}

pub(crate) struct Origin {
    pub(crate) name: &'static str,
    pub(crate) detail: String,
    /// for `key-read`: the index into `Keys::labels`
    pub(crate) key: Option<usize>,
}

fn origin(name: &'static str, detail: impl Into<String>) -> Origin {
    Origin {
        name,
        detail: detail.into(),
        key: None,
    }
}

/// The key symbols of sitting 2a's rule (a) that have at least one bind by its bind list, with a label each.
pub(crate) struct Keys {
    pub(crate) of: HashMap<P<Symbol>, usize>,
    pub(crate) labels: Vec<String>,
}

pub(crate) fn candidates(
    root: &str,
    ctx: &Ctx,
    namer: &mut Namer,
    checker: &mut Checker,
    files: &[P<tsrs_ast::SourceFile>],
) -> (HashMap<P<Symbol>, usize>, Vec<String>, Vec<P<Node>>) {
    let mut cand: HashMap<P<Symbol>, usize> = HashMap::new();
    let mut labels: Vec<String> = Vec::new();
    let mut classes: Vec<P<Node>> = Vec::new();
    for &file in files {
        if is_test_path(file.file_name()) {
            continue;
        }
        let mut found = Vec::new();
        for_each_node(file.as_node(), &mut |n| {
            if n.kind() == Kind::ClassDeclaration {
                found.push(n);
            }
        });
        for c in found {
            let Some(e) = extends_expr(c).map(strip_expr) else {
                continue;
            };
            if e.kind() != Kind::CallExpression || !namer.by_name(ctx, checker, e).external() {
                continue;
            }
            let Some(sym) = checker.get_symbol_of_declaration_exported(c) else {
                continue;
            };
            let sym = canon(checker, sym);
            let text = file.text();
            labels.push(format!(
                "{}:{} {}",
                crate::keys::rel_name(root, c),
                line_of(text, start_of(text, c)),
                name_text(c).unwrap_or_else(|| "?".into())
            ));
            cand.insert(sym, labels.len() - 1);
            classes.push(c);
        }
    }
    (cand, labels, classes)
}

pub(crate) fn bound_keys(
    root: &str,
    ctx: &Ctx,
    namer: &mut Namer,
    checker: &mut Checker,
    files: &[P<tsrs_ast::SourceFile>],
) -> Keys {
    let (cand, labels, classes) = candidates(root, ctx, namer, checker, files);
    let mut bound = vec![false; labels.len()];
    for &file in files {
        let mut nodes = Vec::new();
        for_each_node(file.as_node(), &mut |n| {
            if matches!(
                n.kind(),
                Kind::CallExpression
                    | Kind::NewExpression
                    | Kind::JsxOpeningElement
                    | Kind::JsxSelfClosingElement
            ) {
                nodes.push(n);
            }
        });
        for n in nodes {
            match n.kind() {
                Kind::CallExpression | Kind::NewExpression => {
                    let hits: Vec<usize> = n
                        .arguments()
                        .iter()
                        .filter_map(|a| key_of_expr(checker, *a, &cand))
                        .collect();
                    if hits.is_empty() {
                        continue;
                    }
                    let bn = namer.by_name(ctx, checker, n);
                    if !bn.external() {
                        continue;
                    }
                    if callee_label(&bn, n).1 {
                        for k in hits {
                            bound[k] = true;
                        }
                    }
                }
                _ => {
                    let tag = strip_expr(n.tag_name());
                    if tag.kind() != Kind::PropertyAccessExpression
                        || tag.as_property_access_expression().name().text() != "Provider"
                    {
                        continue;
                    }
                    let head = strip_expr(tag.expression().expect("access has an expression"));
                    if head.kind() != Kind::Identifier {
                        continue;
                    }
                    if let Some(k) =
                        canon_of_name(checker, head).and_then(|s| cand.get(&s).copied())
                    {
                        bound[k] = true;
                    }
                }
            }
        }
    }
    // the key's own `extends` call with an object argument that has a member `make`
    for (k, class) in classes.iter().enumerate() {
        let mut cur = extends_expr(*class).map(strip_expr);
        while let Some(e) = cur {
            if e.kind() != Kind::CallExpression {
                break;
            }
            for a in e.arguments() {
                let a = strip_expr(*a);
                if a.kind() == Kind::ObjectLiteralExpression
                    && a.properties()
                        .iter()
                        .any(|p| p.name().is_some_and(|x| x.text() == "make"))
                {
                    bound[k] = true;
                }
            }
            cur = e.expression().map(strip_expr);
        }
    }
    let mut of = HashMap::new();
    for (sym, k) in cand {
        if bound[k] {
            of.insert(sym, k);
        }
    }
    Keys { of, labels }
}

pub(crate) fn judge(ctx: &Ctx, checker: &mut Checker, n: P<Node>) -> Judged {
    let Some(d) = checker.get_resolved_signature_exported(n).declaration() else {
        if n.kind() == Kind::NewExpression
            && let Some(name) = callee_name_node(n)
            && let Some(sym) = symbol_of_name(checker, name)
        {
            let sym = canon(checker, sym);
            let decls = sym.declarations();
            if !decls.is_empty()
                && decls
                    .iter()
                    .all(|d| is_project_symbol_decl(ctx.program, *d))
                && decls
                    .iter()
                    .any(|d| matches!(d.kind(), Kind::ClassDeclaration | Kind::ClassExpression))
            {
                return Judged::Resolved("implicit constructor");
            }
        }
        return Judged::Open("none".into());
    };
    if !is_project_symbol_decl(ctx.program, d) {
        return Judged::Open(format!("{:?} {}", d.kind(), sig_line(ctx.program, d)));
    }
    if d.body().is_some() {
        return Judged::Resolved("body");
    }
    match d.kind() {
        Kind::ClassDeclaration | Kind::ClassExpression => Judged::Resolved("class"),
        Kind::FunctionDeclaration | Kind::MethodDeclaration | Kind::Constructor => {
            let implemented = checker
                .get_symbol_of_declaration_exported(d)
                .is_some_and(|s| {
                    s.declarations().iter().any(|x| {
                        matches!(
                            x.kind(),
                            Kind::FunctionDeclaration | Kind::MethodDeclaration | Kind::Constructor
                        ) && x.body().is_some()
                    })
                });
            if implemented {
                Judged::Resolved("overload implementation")
            } else {
                Judged::Open(format!(
                    "{:?} (no body) {}",
                    d.kind(),
                    sig_line(ctx.program, d)
                ))
            }
        }
        k => Judged::Open(format!("{k:?} {}", sig_line(ctx.program, d))),
    }
}

/// The callee of a site, as the expression written.
pub(crate) fn callee_expr(site: P<Node>) -> Option<P<Node>> {
    match site.kind() {
        Kind::CallExpression | Kind::NewExpression => site.expression(),
        Kind::TaggedTemplateExpression => Some(site.as_tagged_template_expression().tag()),
        Kind::JsxOpeningElement | Kind::JsxSelfClosingElement => Some(site.tag_name()),
        _ => None,
    }
}

/// `a` in `a.b.c()`, `a` in `a()`, `a` in `a().b()`.
pub(crate) fn leftmost(site: P<Node>) -> Option<(P<Node>, bool)> {
    let first = strip_expr(callee_expr(site)?);
    let direct = first.kind() == Kind::Identifier;
    let mut cur = first;
    loop {
        cur = strip_expr(cur);
        match cur.kind() {
            Kind::PropertyAccessExpression
            | Kind::ElementAccessExpression
            | Kind::CallExpression
            | Kind::AwaitExpression => cur = cur.expression()?,
            Kind::TaggedTemplateExpression => cur = cur.as_tagged_template_expression().tag(),
            _ => return Some((cur, direct)),
        }
    }
}

/// From a name taken out of a pattern up to the declaration that owns the pattern.
pub(crate) fn root_of(mut d: P<Node>) -> P<Node> {
    while d.kind() == Kind::BindingElement {
        match d.parent().and_then(|p| p.parent()) {
            Some(pp) => d = pp,
            None => break,
        }
    }
    d
}

fn class_label(checker: &mut Checker, call: P<Node>) -> String {
    match checker.get_resolved_signature_exported(call).declaration() {
        Some(d) => class_of(checker, d).label().to_string(),
        None => "-".into(),
    }
}

pub(crate) struct Env<'a> {
    pub(crate) ctx: &'a Ctx<'a>,
    pub(crate) keys: &'a Keys,
    pub(crate) module_file: &'a HashMap<String, String>,
}

fn base_text(env: &Env, namer: &mut Namer, checker: &mut Checker, call: P<Node>) -> Base {
    namer.base(env.ctx, checker, call, env.module_file)
}

/// The origin of a name: the four variable origins, or nothing.
fn from_variable(
    env: &Env,
    namer: &mut Namer,
    checker: &mut Checker,
    var: P<Node>,
    direct: bool,
) -> Option<Origin> {
    let init = var.initializer()?;
    let init = strip_expr(init);
    if direct
        && var.kind() == Kind::VariableDeclaration
        && tsrs_ast::is_var_const(var)
        && init.kind() == Kind::CallExpression
        && init
            .arguments()
            .iter()
            .any(|a| is_function_in_place(strip_expr(*a)))
    {
        let base = base_text(env, namer, checker, init);
        let class = class_label(checker, init);
        return Some(origin("wrapped", format!("{} class {class}", base.text())));
    }
    let is_read = match init.kind() {
        Kind::AwaitExpression => true,
        Kind::YieldExpression => init.as_yield_expression().asterisk_token().is_some(),
        _ => false,
    };
    if is_read
        && let Some(operand) = init.expression()
        && let Some(k) = key_of_expr(checker, operand, &env.keys.of)
    {
        let mut o = origin("key-read", env.keys.labels[k].clone());
        o.key = Some(k);
        return Some(o);
    }
    let mut peeled = init;
    loop {
        peeled = strip_expr(peeled);
        match peeled.kind() {
            Kind::AwaitExpression | Kind::YieldExpression => match peeled.expression() {
                Some(e) => peeled = e,
                None => break,
            },
            _ => break,
        }
    }
    if matches!(peeled.kind(), Kind::CallExpression | Kind::NewExpression) {
        match base_text(env, namer, checker, peeled) {
            Base::Held => {
                return Some(origin("project-result", squash(&callee_text(peeled), 60)));
            }
            b @ (Base::Library(_) | Base::Unspelled(_)) => {
                let class = class_label(checker, peeled);
                return Some(origin("lib-result", format!("{} class {class}", b.text())));
            }
            Base::NoName => {}
        }
    }
    None
}

pub(crate) fn origin_of(
    env: &Env,
    namer: &mut Namer,
    checker: &mut Checker,
    site: P<Node>,
) -> Origin {
    let Some((left, direct)) = leftmost(site) else {
        return origin("other", "no callee");
    };
    if left.kind() == Kind::ThisKeyword {
        return origin("this", "");
    }
    if left.kind() != Kind::Identifier {
        return origin("other", format!("leftmost is {:?}", left.kind()));
    }
    let Some(sym0) = checker.get_symbol_at_location_exported(left) else {
        return origin("other", "leftmost name has no symbol");
    };
    let is_alias = sym0.flags().intersects(SymbolFlags::Alias);
    let target = if is_alias {
        symbol_of_name(checker, left).unwrap_or(sym0)
    } else {
        sym0
    };
    let target = canon(checker, target);
    let decls: Vec<P<Node>> = target.declarations().to_vec();
    let roots: Vec<P<Node>> = decls.iter().map(|d| root_of(*d)).collect();
    for r in &roots {
        if r.kind() == Kind::VariableDeclaration
            && let Some(o) = from_variable(env, namer, checker, *r, direct && r == &decls[0])
        {
            return o;
        }
    }
    if let Some(p) = roots.iter().find(|r| r.kind() == Kind::Parameter) {
        let ty = p
            .type_node()
            .map(|t| squash(&text_of(file_of(t).text(), t), 60))
            .unwrap_or_else(|| "(no type written)".into());
        return origin("parameter", ty);
    }
    if is_alias {
        if !decls.is_empty()
            && decls
                .iter()
                .all(|d| is_project_symbol_decl(env.ctx.program, *d))
        {
            let d = decls[0];
            return origin(
                "import",
                format!("{:?} {}", d.kind(), sig_line(env.ctx.program, d)),
            );
        }
        let how = if decls.is_empty() {
            "unresolved"
        } else {
            "library-declared"
        };
        return origin("other", format!("alias, {how}: `{}`", import_module(sym0)));
    }
    match roots.first() {
        Some(r) => origin("other", describe_root(env, checker, *r)),
        None => origin("other", "no declaration"),
    }
}

/// The module specifier of the import that brought a name in.
fn import_module(sym: P<Symbol>) -> String {
    for d in sym.declarations() {
        let mut cur = Some(*d);
        while let Some(n) = cur {
            if n.kind() == Kind::ImportDeclaration
                && let Some(m) = n.module_specifier()
            {
                return m.text().to_string();
            }
            cur = n.parent();
        }
    }
    "?".into()
}

/// What a name that no origin took is, as a shape: its declaration, and for a variable what it was given.
fn describe_root(env: &Env, checker: &mut Checker, r: P<Node>) -> String {
    match r.kind() {
        Kind::VariableDeclaration => match r.initializer().map(strip_expr) {
            Some(i) if matches!(i.kind(), Kind::YieldExpression | Kind::AwaitExpression) => {
                let operand = i.expression().map(strip_expr);
                let whose = operand
                    .and_then(|o| match o.kind() {
                        Kind::Identifier => Some(o),
                        Kind::PropertyAccessExpression => {
                            Some(o.as_property_access_expression().name())
                        }
                        _ => None,
                    })
                    .and_then(|n| symbol_of_name(checker, n))
                    .map(|s| {
                        let decls = s.declarations();
                        if decls.is_empty() {
                            "no declaration"
                        } else if decls
                            .iter()
                            .all(|d| is_project_symbol_decl(env.ctx.program, *d))
                        {
                            "project name"
                        } else {
                            "library name"
                        }
                    })
                    .unwrap_or("not a name");
                format!(
                    "variable, init {:?} of {} ({whose})",
                    i.kind(),
                    operand.map_or("nothing".to_string(), |o| format!("{:?}", o.kind()))
                )
            }
            Some(i) => format!("variable, init {:?}", i.kind()),
            None => format!(
                "variable, no init, in {:?}",
                r.parent()
                    .and_then(|p| p.parent())
                    .map_or(Kind::Unknown, |p| p.kind())
            ),
        },
        Kind::ClassDeclaration | Kind::ClassExpression => {
            let ext = extends_expr(r).map(strip_expr);
            format!(
                "class, extends {}",
                ext.map_or("nothing".to_string(), |e| format!("{:?}", e.kind()))
            )
        }
        Kind::FunctionDeclaration | Kind::MethodDeclaration if r.body().is_none() => {
            format!("{:?} (no body)", r.kind())
        }
        k => format!("{k:?}"),
    }
}

fn top(title: &str, counts: &BTreeMap<String, usize>, n: usize) {
    let mut v: Vec<_> = counts.iter().collect();
    v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    println!("-- {title} ({} different)", v.len());
    for (k, c) in v.into_iter().take(n) {
        println!("  {c:6} {k}");
    }
}

pub fn ground(args: &[String]) {
    let dir = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .expect("ground <dir>");
    with_program(dir, |root, program, checker, host| {
        let t = Instant::now();
        let ctx = make_ctx(root, program, host);
        let mut sig_index: HashMap<P<Node>, BTreeSet<String>> = HashMap::new();
        let mut names: HashMap<P<Symbol>, BTreeSet<String>> = HashMap::new();
        build_row_index(&ctx, checker, &mut sig_index, &mut names);
        let mut namer = Namer::new(names);
        let module_file = module_files(&ctx, checker, &namer);
        let files: Vec<P<tsrs_ast::SourceFile>> = program
            .get_source_files()
            .iter()
            .copied()
            .filter(|f| is_project_file(program, *f))
            .collect();
        let keys = bound_keys(root, &ctx, &mut namer, checker, &files);
        eprintln!(
            "row index + keys ({} bound): {:?}",
            keys.of.len(),
            t.elapsed()
        );
        let env = Env {
            ctx: &ctx,
            keys: &keys,
            module_file: &module_file,
        };

        let (mut looked, mut library, mut unspelled, mut resolved) =
            (0usize, 0usize, 0usize, 0usize);
        let mut resolved_by: BTreeMap<&'static str, usize> = BTreeMap::new();
        // (file, offset, line)
        let mut lines: Vec<(String, usize, String)> = Vec::new();
        let mut per_origin: BTreeMap<&'static str, BTreeMap<String, usize>> = BTreeMap::new();
        let mut others: Vec<(String, usize, String)> = Vec::new();
        let mut other_members: BTreeMap<String, usize> = BTreeMap::new();
        for &file in &files {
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
                looked += 1;
                let base = namer.base(&ctx, checker, n, &module_file);
                match base {
                    Base::Library(_) => {
                        library += 1;
                        continue;
                    }
                    Base::Unspelled(_) => {
                        library += 1;
                        unspelled += 1;
                        continue;
                    }
                    Base::Held | Base::NoName => {}
                }
                let sig = match judge(&ctx, checker, n) {
                    Judged::Resolved(how) => {
                        resolved += 1;
                        *resolved_by.entry(how).or_default() += 1;
                        continue;
                    }
                    Judged::Open(sig) => sig,
                };
                let mut o = origin_of(&env, &mut namer, checker, n);
                if o.name == "other" {
                    let kind = match n.kind() {
                        Kind::NewExpression => "new",
                        Kind::CallExpression => "call",
                        Kind::TaggedTemplateExpression => "tagged",
                        _ => "jsx",
                    };
                    o.detail = format!("{kind}: {}", o.detail);
                    let c = callee_text(n);
                    let member = if c.contains('.') {
                        format!("_.{}", c.rsplit('.').next().unwrap_or(""))
                    } else {
                        "(a bare name)".to_string()
                    };
                    *other_members.entry(member).or_default() += 1;
                }
                *per_origin
                    .entry(o.name)
                    .or_default()
                    .entry(o.detail.clone())
                    .or_default() += 1;
                let text = file.text();
                let off = start_of(text, n);
                let site = site_of(root, n);
                let callee = callee_text(n);
                let rel = crate::keys::rel_name(root, n);
                lines.push((
                    rel.clone(),
                    off,
                    format!("{site}\t{callee}\t{}\t{}\t{sig}", o.name, o.detail),
                ));
                if o.name == "other" {
                    others.push((rel, off, format!("{site}\t{callee}\t{}", o.detail)));
                }
            }
        }
        lines.sort();
        for (_, _, l) in &lines {
            println!("{l}");
        }
        let open = lines.len();
        println!("\n== ground: {dir}");
        println!("sites looked at: {looked}");
        println!("resolved by a project body: {resolved}");
        for (how, c) in &resolved_by {
            println!("    {c:6} {how}");
        }
        println!(
            "calls a library function by name: {library} (of which with no spelling, `?`: {unspelled})"
        );
        println!("open: {open}");
        for (name, details) in &per_origin {
            let c: usize = details.values().sum();
            let pct = if open > 0 {
                100.0 * c as f64 / open as f64
            } else {
                0.0
            };
            println!("    {c:6} {name} ({pct:.1}%)");
        }
        let other_n: usize = per_origin.get("other").map_or(0, |d| d.values().sum());
        if open > 0 && other_n * 4 > open {
            println!("!! STOP CONDITION: `other` is more than a quarter of the open sites");
        }
        println!();
        for (name, details) in &per_origin {
            top(&format!("{name}: top 20 details by sites"), details, 20);
        }
        top(
            "other: the last member of the callee text, top 20",
            &other_members,
            20,
        );
        others.sort();
        println!(
            "\n-- 20 `other` sites, every Nth of the sorted list ({} in all)",
            others.len()
        );
        let step = (others.len() / 20).max(1);
        for (_, _, l) in others.iter().step_by(step).take(20) {
            println!("  {l}");
        }
        println!("time: {:?}", t.elapsed());
    });
}
