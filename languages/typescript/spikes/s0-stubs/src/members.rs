//! Spike 4, sitting 2c (docs/03-typescript/14-stubs/04-s0-measure-and-spikes.md §6.1): where does a read of a key end?
//!
//!   s0-stubs keys --members <dir>

use super::*;
use crate::ground::{Env, Judged, bound_keys, candidates, judge, leftmost, origin_of};
use crate::keys::{callee_label, extends_expr, is_project_file, key_of_expr, rel_name, strip_up};
use typescript_syntax::{Dialect, MarkerStyle, outline};

// ---------------------------------------------------------------------------------------------------- the outline, asked

/// The name ranges of the defs of each file, as `typescript-syntax`'s outline gives them.
#[derive(Default)]
struct Outlines {
    by_file: HashMap<String, HashSet<(u32, u32)>>,
}

fn name_span(n: P<Node>) -> (u32, u32) {
    let text = file_of(n).text();
    let start = start_of(text, n) as u32;
    let end = n.end().source_offset().map_or(start, |e| e);
    (start, end)
}

impl Outlines {
    fn names_a_def(&mut self, name: P<Node>) -> bool {
        let file = file_of(name);
        let key = file.file_name().to_string();
        let set = self.by_file.entry(key).or_insert_with(|| {
            let Some(dialect) = Dialect::from_path(file.file_name()) else {
                return HashSet::new();
            };
            outline(file.text(), dialect, MarkerStyle::docstring("ID"))
                .defs
                .iter()
                .map(|d| (d.name_range.start, d.name_range.end))
                .collect()
        });
        set.contains(&name_span(name))
    }
}

// ---------------------------------------------------------------------------------------------------- following a bound value

#[derive(Default)]
struct Reached {
    lits: Vec<P<Node>>,
    not_followed: Vec<String>,
}

struct Walk<'a> {
    ctx: &'a Ctx<'a>,
    module_file: &'a HashMap<String, String>,
}

fn collect_returns(node: P<Node>, out: &mut Vec<P<Node>>) {
    node.for_each_child(&mut |c| {
        match c.kind() {
            Kind::ReturnStatement => out.push(c),
            Kind::FunctionDeclaration
            | Kind::FunctionExpression
            | Kind::ArrowFunction
            | Kind::MethodDeclaration
            | Kind::GetAccessor
            | Kind::SetAccessor
            | Kind::Constructor
            | Kind::ClassDeclaration
            | Kind::ClassExpression => {}
            _ => collect_returns(c, out),
        }
        false
    });
}

fn follow_fn(w: &Walk, namer: &mut Namer, checker: &mut Checker, f: P<Node>, out: &mut Reached) {
    let Some(body) = f.body() else {
        out.not_followed.push("function without a body".into());
        return;
    };
    if body.kind() != Kind::Block {
        follow(w, namer, checker, body, 1, out);
        return;
    }
    let mut returns = Vec::new();
    collect_returns(body, &mut returns);
    if returns.is_empty() {
        out.not_followed.push("function with no return".into());
    }
    for r in returns {
        match r.expression() {
            Some(e) => follow(w, namer, checker, e, 1, out),
            None => out.not_followed.push("return with no value".into()),
        }
    }
}

fn follow(
    w: &Walk,
    namer: &mut Namer,
    checker: &mut Checker,
    e: P<Node>,
    names_left: u8,
    out: &mut Reached,
) {
    let e = strip_expr(e);
    match e.kind() {
        Kind::ObjectLiteralExpression => out.lits.push(e),
        Kind::ArrowFunction | Kind::FunctionExpression | Kind::MethodDeclaration => {
            follow_fn(w, namer, checker, e, out)
        }
        Kind::CallExpression => {
            let callee = strip_expr(e.expression().expect("a call has a callee"));
            let name = (callee.kind() == Kind::PropertyAccessExpression)
                .then(|| callee.as_property_access_expression().name().text());
            if name == Some("of")
                && !e.arguments().is_empty()
                && matches!(
                    namer.base(w.ctx, checker, e, w.module_file),
                    Base::Library(_) | Base::Unspelled(_)
                )
            {
                follow(w, namer, checker, e.arguments()[0], names_left, out);
                return;
            }
            if name == Some("pipe") {
                follow(
                    w,
                    namer,
                    checker,
                    callee.expression().expect("access"),
                    names_left,
                    out,
                );
                return;
            }
            let fns: Vec<P<Node>> = e
                .arguments()
                .iter()
                .map(|a| strip_expr(*a))
                .filter(|a| is_function_in_place(*a))
                .collect();
            if fns.is_empty() {
                out.not_followed.push("CallExpression".into());
            }
            for f in fns {
                follow_fn(w, namer, checker, f, out);
            }
        }
        Kind::Identifier => {
            if names_left == 0 {
                out.not_followed.push("a second name".into());
                return;
            }
            let Some(sym) = canon_of_name_(checker, e) else {
                out.not_followed.push("name with no symbol".into());
                return;
            };
            let decl = sym.declarations().iter().find(|d| {
                d.kind() == Kind::VariableDeclaration
                    && tsrs_ast::is_var_const(**d)
                    && is_project_symbol_decl(w.ctx.program, **d)
                    && d.initializer().is_some()
            });
            match decl {
                Some(d) => follow(
                    w,
                    namer,
                    checker,
                    d.initializer().expect("checked"),
                    names_left - 1,
                    out,
                ),
                None => out.not_followed.push(format!(
                    "name of {}",
                    sym.declarations()
                        .first()
                        .map_or("nothing".to_string(), |d| format!("{:?}", d.kind()))
                )),
            }
        }
        k => out.not_followed.push(format!("{k:?}")),
    }
}

fn canon_of_name_(checker: &mut Checker, n: P<Node>) -> Option<P<Symbol>> {
    let s = symbol_of_name(checker, n)?;
    Some(canon(checker, s))
}

// ---------------------------------------------------------------------------------------------------- what a member is

struct Member {
    name: String,
    kind: &'static str,
    detail: String,
    text: String,
}

fn name_of_symbol(
    outlines: &mut Outlines,
    ctx: &Ctx,
    checker: &mut Checker,
    sym: Option<P<Symbol>>,
) -> (&'static str, String) {
    let Some(sym) = sym else {
        return ("name of a non-def", "no symbol".into());
    };
    let sym = resolve_alias(checker, sym);
    let sym = canon(checker, sym);
    let decls = sym.declarations();
    if decls.is_empty() {
        return ("name of a non-def", "no declaration".into());
    }
    let project: Vec<&P<Node>> = decls
        .iter()
        .filter(|d| is_project_symbol_decl(ctx.program, **d))
        .collect();
    if project.is_empty() {
        return ("name of a non-def", "library declaration".into());
    }
    for d in &project {
        if let Some(n) = d.name()
            && n.kind() == Kind::Identifier
            && outlines.names_a_def(n)
        {
            return ("name of a def", format!("{:?}", d.kind()));
        }
    }
    let d = project[0];
    let init = if matches!(
        d.kind(),
        Kind::VariableDeclaration
            | Kind::PropertyDeclaration
            | Kind::Parameter
            | Kind::BindingElement
    ) {
        d.initializer()
            .map(|i| format!("{:?}", strip_expr(i).kind()))
            .unwrap_or_else(|| "none".into())
    } else {
        "-".into()
    };
    ("name of a non-def", format!("{:?}, init {init}", d.kind()))
}

fn classify(outlines: &mut Outlines, ctx: &Ctx, checker: &mut Checker, p: P<Node>) -> Member {
    let text = squash(&text_of(file_of(p).text(), p), 80);
    let name = match p.kind() {
        Kind::SpreadAssignment => "...".to_string(),
        _ => name_text(p).unwrap_or_else(|| "?".into()),
    };
    let make = |kind: &'static str, detail: String| Member {
        name: name.clone(),
        kind,
        detail,
        text: text.clone(),
    };
    match p.kind() {
        Kind::MethodDeclaration | Kind::GetAccessor | Kind::SetAccessor => {
            make("method", format!("{:?}", p.kind()))
        }
        Kind::ShorthandPropertyAssignment => {
            let sym = checker.get_shorthand_assignment_value_symbol(Some(p));
            let (k, d) = name_of_symbol(outlines, ctx, checker, sym);
            make(k, d)
        }
        Kind::PropertyAssignment => {
            let value = strip_expr(p.initializer().expect("a property has a value"));
            let is_fn = is_function_in_place(value);
            let is_wrapped = value.kind() == Kind::CallExpression
                && value
                    .arguments()
                    .iter()
                    .any(|a| is_function_in_place(strip_expr(*a)));
            if (is_fn || is_wrapped)
                && let Some(n) = p.name()
                && outlines.names_a_def(n)
            {
                return make("def by D21 or D76", format!("{:?}", value.kind()));
            }
            if is_fn {
                return make("arrow in place", format!("{:?}", value.kind()));
            }
            if is_wrapped {
                return make("wrapped function in place", String::new());
            }
            match value.kind() {
                Kind::Identifier => {
                    let sym = canon_of_name_(checker, value);
                    let (k, d) = name_of_symbol(outlines, ctx, checker, sym);
                    make(k, d)
                }
                Kind::PropertyAccessExpression => {
                    let sym = canon_of_name_(checker, value.as_property_access_expression().name());
                    let (k, d) = name_of_symbol(outlines, ctx, checker, sym);
                    make(k, d)
                }
                k => make("other", format!("{k:?}")),
            }
        }
        k => make("other", format!("{k:?}")),
    }
}

// ---------------------------------------------------------------------------------------------------- binds

struct Bind {
    key: usize,
    site: String,
    callee: String,
    own: bool,
    reached: Reached,
    members: Vec<Member>,
}

impl Bind {
    fn status(&self) -> String {
        match (
            self.reached.lits.is_empty(),
            self.reached.not_followed.is_empty(),
        ) {
            (false, true) => "literal".into(),
            (false, false) => "partly".into(),
            (true, _) => "not followed".into(),
        }
    }
}

/// The member a call on a key-read value ends at.
fn member_called(checker: &mut Checker, site: P<Node>) -> String {
    let Some((left, _)) = leftmost(site) else {
        return "(no callee)".into();
    };
    if let Some(sym) = checker.get_symbol_at_location_exported(left)
        && let Some(d) = sym.declarations().first()
        && d.kind() == Kind::BindingElement
    {
        let mut b = *d;
        while let Some(outer) = b.parent().and_then(|p| p.parent())
            && outer.kind() == Kind::BindingElement
        {
            b = outer;
        }
        if b.parent()
            .is_some_and(|p| p.kind() == Kind::ArrayBindingPattern)
        {
            return "(array pattern)".into();
        }
        return b
            .property_name()
            .or_else(|| b.name())
            .map_or("?".into(), |n| n.text().to_string());
    }
    let Some(callee) = crate::ground::callee_expr(site) else {
        return "(no callee)".into();
    };
    let mut cur = strip_expr(callee);
    let mut accesses: Vec<String> = Vec::new();
    loop {
        cur = strip_expr(cur);
        match cur.kind() {
            Kind::PropertyAccessExpression => {
                accesses.push(
                    cur.as_property_access_expression()
                        .name()
                        .text()
                        .to_string(),
                );
                cur = cur.expression().expect("access");
            }
            Kind::ElementAccessExpression => {
                let a = cur.as_element_access_expression().argument_expression();
                accesses.push(if a.kind() == Kind::StringLiteral {
                    a.text().to_string()
                } else {
                    "[computed]".into()
                });
                cur = cur.expression().expect("access");
            }
            Kind::CallExpression | Kind::AwaitExpression => match cur.expression() {
                Some(e) => cur = e,
                None => break,
            },
            Kind::TaggedTemplateExpression => cur = cur.as_tagged_template_expression().tag(),
            _ => break,
        }
    }
    accesses
        .last()
        .cloned()
        .unwrap_or_else(|| "(the value itself)".into())
}

fn count_lines(title: &str, counts: &BTreeMap<String, usize>, n: usize) {
    let mut v: Vec<_> = counts.iter().collect();
    v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    println!("-- {title} ({} different)", v.len());
    for (k, c) in v.into_iter().take(n) {
        println!("  {c:6} {k}");
    }
}

pub fn members(args: &[String]) {
    let dir = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .expect("keys --members <dir>");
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
        let (cand, labels, classes) = candidates(root, &ctx, &mut namer, checker, &files);
        let walk = Walk {
            ctx: &ctx,
            module_file: &module_file,
        };
        let mut outlines = Outlines::default();
        let key_file: Vec<String> = classes.iter().map(|c| rel_name(root, *c)).collect();

        // ---- the binds, outside tests
        let mut binds: Vec<Bind> = Vec::new();
        for &file in &files {
            if is_test_path(file.file_name()) {
                continue;
            }
            let mut nodes = Vec::new();
            for_each_node(file.as_node(), &mut |n| {
                if matches!(n.kind(), Kind::CallExpression | Kind::NewExpression) {
                    nodes.push(n);
                }
            });
            let fname = rel_name(root, file.as_node());
            for n in nodes {
                let args = n.arguments();
                let hits: Vec<(usize, usize)> = args
                    .iter()
                    .enumerate()
                    .filter_map(|(i, a)| key_of_expr(checker, *a, &cand).map(|k| (i, k)))
                    .collect();
                if hits.is_empty() {
                    continue;
                }
                let bn = namer.by_name(&ctx, checker, n);
                if !bn.external() {
                    continue;
                }
                let (callee, is_bind) = callee_label(&bn, n);
                if !is_bind {
                    continue;
                }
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
                    let mut reached = Reached::default();
                    match value {
                        Some(v) => follow(&walk, &mut namer, checker, v, 1, &mut reached),
                        None => reached.not_followed.push("no value argument".into()),
                    }
                    binds.push(Bind {
                        key: k,
                        site: site_of(root, n),
                        callee: callee.clone(),
                        own: fname == key_file[k],
                        reached,
                        members: Vec::new(),
                    });
                }
            }
        }
        // the key's own `extends` call: an object argument with a member `make`
        for (k, class) in classes.iter().enumerate() {
            if is_test_path(file_of(*class).file_name()) {
                continue;
            }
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
                        if p.name().is_none_or(|x| x.text() != "make") {
                            continue;
                        }
                        let value = match p.kind() {
                            Kind::PropertyAssignment => p.initializer(),
                            Kind::ShorthandPropertyAssignment => p.name(),
                            Kind::MethodDeclaration => Some(*p),
                            _ => None,
                        };
                        let mut reached = Reached::default();
                        match value {
                            Some(v) => follow(&walk, &mut namer, checker, v, 1, &mut reached),
                            None => reached.not_followed.push("no value".into()),
                        }
                        binds.push(Bind {
                            key: k,
                            site: site_of(root, *p),
                            callee: "make-option".into(),
                            own: true,
                            reached,
                            members: Vec::new(),
                        });
                    }
                }
                cur = e.expression().map(strip_expr);
            }
        }
        binds.sort_by(|a, b| (&a.site, a.key).cmp(&(&b.site, b.key)));
        let mut member_lines: Vec<String> = Vec::new();
        for b in &mut binds {
            let lits = b.reached.lits.clone();
            for lit in lits {
                for p in lit.properties() {
                    let m = classify(&mut outlines, &ctx, checker, *p);
                    member_lines.push(format!(
                        "member\t{}\t{}\t{}\t{}\t{}\t{}",
                        labels[b.key], b.site, m.name, m.kind, m.detail, m.text
                    ));
                    b.members.push(m);
                }
            }
        }
        for b in &binds {
            println!(
                "bind\t{}\t{}\t{}\t{}\t{}\t{}",
                labels[b.key],
                b.site,
                b.callee,
                if b.own { "own" } else { "other" },
                b.status(),
                b.reached.not_followed.join(",")
            );
        }
        for l in &member_lines {
            println!("{l}");
        }

        // ---- the reads
        let keys = bound_keys(root, &ctx, &mut namer, checker, &files);
        let env = Env {
            ctx: &ctx,
            keys: &keys,
            module_file: &module_file,
        };
        let mut reads: Vec<(String, usize, String)> = Vec::new();
        let mut by_outcome: BTreeMap<String, usize> = BTreeMap::new();
        let mut examples: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut per_key: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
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
                if matches!(
                    namer.base(&ctx, checker, n, &module_file),
                    Base::Library(_) | Base::Unspelled(_)
                ) {
                    continue;
                }
                if matches!(judge(&ctx, checker, n), Judged::Resolved(_)) {
                    continue;
                }
                let o = origin_of(&env, &mut namer, checker, n);
                let (Some(k), "key-read") = (o.key, o.name) else {
                    continue;
                };
                let member = member_called(checker, n);
                let own: Vec<&Bind> = binds.iter().filter(|b| b.key == k && b.own).collect();
                let mut outcomes: BTreeSet<String> = BTreeSet::new();
                let mut text = "-".to_string();
                if own.is_empty() {
                    outcomes.insert("no bind in the own file".into());
                }
                for b in &own {
                    if b.reached.lits.is_empty() {
                        outcomes.insert("bind value not followed".into());
                        continue;
                    }
                    let found: Vec<&Member> =
                        b.members.iter().filter(|m| m.name == member).collect();
                    if found.is_empty() {
                        outcomes.insert("no such member".into());
                    }
                    for m in found {
                        outcomes.insert(m.kind.to_string());
                        text = m.text.clone();
                    }
                }
                let outcome = if outcomes.len() == 1 {
                    outcomes.iter().next().expect("one").clone()
                } else {
                    "mixed".into()
                };
                let detail = if outcome == "mixed" {
                    format!(
                        " ({})",
                        outcomes.iter().cloned().collect::<Vec<_>>().join(" / ")
                    )
                } else {
                    String::new()
                };
                let site = site_of(root, n);
                *by_outcome.entry(outcome.clone()).or_default() += 1;
                *per_key
                    .entry(labels[k].clone())
                    .or_default()
                    .entry(outcome.clone())
                    .or_default() += 1;
                let ex = examples.entry(outcome.clone()).or_default();
                if ex.len() < 3 {
                    ex.push(format!("{site}\t{member}\t{text}{detail}"));
                }
                reads.push((
                    rel_name(root, n),
                    start_of(file.text(), n),
                    format!("read\t{site}\t{}\t{member}\t{outcome}{detail}", labels[k]),
                ));
            }
        }
        reads.sort();
        for (_, _, l) in &reads {
            println!("{l}");
        }

        // ---- totals
        let nb = binds.len();
        println!("\n== members: {dir}");
        println!(
            "binds outside tests: {nb} ({} own file, {} other)",
            binds.iter().filter(|b| b.own).count(),
            binds.iter().filter(|b| !b.own).count()
        );
        let mut by_status: BTreeMap<String, usize> = BTreeMap::new();
        let mut nf_kinds: BTreeMap<String, usize> = BTreeMap::new();
        let mut by_callee: BTreeMap<String, usize> = BTreeMap::new();
        for b in &binds {
            *by_status.entry(b.status()).or_default() += 1;
            *by_callee.entry(b.callee.clone()).or_default() += 1;
            for k in &b.reached.not_followed {
                *nf_kinds.entry(k.clone()).or_default() += 1;
            }
        }
        count_lines("binds by how far they were followed", &by_status, 10);
        count_lines("binds by callee", &by_callee, 12);
        count_lines(
            "what was not followed (per stop, a bind may have several)",
            &nf_kinds,
            20,
        );
        let not_followed = by_status.get("not followed").copied().unwrap_or(0);
        if nb > 0 && not_followed * 4 > nb {
            println!("!! STOP CONDITION: more than a quarter of the binds are `not followed`");
        }
        let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
        for b in &binds {
            for m in &b.members {
                *by_kind.entry(m.kind.to_string()).or_default() += 1;
            }
        }
        count_lines("members by kind", &by_kind, 10);
        let mut non_def: BTreeMap<String, usize> = BTreeMap::new();
        let mut other_kind: BTreeMap<String, usize> = BTreeMap::new();
        for b in &binds {
            for m in &b.members {
                if m.kind == "name of a non-def" {
                    *non_def.entry(m.detail.clone()).or_default() += 1;
                }
                if m.kind == "other" {
                    *other_kind.entry(m.detail.clone()).or_default() += 1;
                }
            }
        }
        count_lines("name of a non-def, by declaration", &non_def, 10);
        count_lines("other, by kind", &other_kind, 10);
        let total_reads: usize = by_outcome.values().sum();
        println!("\nkey-read sites: {total_reads}");
        count_lines("key-read sites by where they end", &by_outcome, 20);
        let def_end = by_outcome.get("name of a def").copied().unwrap_or(0)
            + by_outcome.get("method").copied().unwrap_or(0);
        println!(
            "ends at a def (`name of a def` + `method`): {def_end} of {total_reads}; plus `def by D21 or D76`: {}",
            by_outcome.get("def by D21 or D76").copied().unwrap_or(0)
        );
        for (outcome, ex) in &examples {
            println!("-- examples: {outcome}");
            for e in ex {
                println!("  {e}");
            }
        }
        let mut keyed: Vec<(&String, &BTreeMap<String, usize>)> = per_key.iter().collect();
        keyed.sort_by(|a, b| {
            b.1.values()
                .sum::<usize>()
                .cmp(&a.1.values().sum::<usize>())
                .then(a.0.cmp(b.0))
        });
        println!("-- top 20 keys by key-read sites");
        for (k, kinds) in keyed.into_iter().take(20) {
            let total: usize = kinds.values().sum();
            let kinds: Vec<String> = kinds.iter().map(|(a, c)| format!("{a} {c}")).collect();
            println!("  {total:6} {k}: {}", kinds.join(", "));
        }
        println!("time: {:?}", t.elapsed());
    });
}
