//! W0 spike A: for every `const x = <call>` whose call, on its spine, has a function written in place as its first argument, print the callee,
//! the class (07 §3), and the two declared types: the parameter the function goes to and the return type, from the signature the call resolved
//! to, **before** its type parameters are replaced by the call's types.
//!
//! usage: w0-wrapper-declaration <project dir containing tsconfig.json>

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tsrs_ast::{Kind, Node, SymbolFlags};
use tsrs_checker::{Checker, SignatureKind, TypeFlags};
use tsrs_compiler::{Context, ProgramOptions, ProgramRegions};
use tsrs_core::arena::Region;
use tsrs_core::{CompilerOptions, P};
use tsrs_tsoptions::ParseConfigHost;
use tsrs_vfs::{FS, bundled, cachedvfs, osvfs};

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

fn line_of(text: &str, offset: usize) -> usize {
    1 + text.as_bytes()[..offset.min(text.len())].iter().filter(|&&b| b == b'\n').count()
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

/// The callee spelled as `spell_call` does: a call inside the callee is `f()`, other text is kept.
fn spell_callee(text: &str, callee: P<Node>) -> String {
    match callee.kind() {
        Kind::CallExpression => format!("{}()", spell_callee(text, callee.expression().unwrap())),
        Kind::ParenthesizedExpression | Kind::AsExpression | Kind::SatisfiesExpression | Kind::NonNullExpression => {
            spell_callee(text, callee.expression().unwrap())
        }
        _ => squash(&text_of(text, callee), 60).replace(' ', ""),
    }
}

fn is_function_in_place(node: P<Node>) -> bool {
    matches!(node.kind(), Kind::ArrowFunction | Kind::FunctionExpression)
}

/// The calls on the spine of an expression, outermost first: the call itself, a call of its result (`f(a)(g)`), the receiver of a `.method(…)` (`f(a).pipe(…)`).
fn spine(mut e: P<Node>) -> Vec<P<Node>> {
    let mut calls = Vec::new();
    loop {
        match e.kind() {
            Kind::CallExpression => {
                calls.push(e);
                e = e.expression().unwrap();
            }
            Kind::PropertyAccessExpression
            | Kind::ElementAccessExpression
            | Kind::ParenthesizedExpression
            | Kind::AsExpression
            | Kind::SatisfiesExpression
            | Kind::NonNullExpression => e = e.expression().unwrap(),
            _ => break,
        }
    }
    calls
}

fn for_each_node(node: P<Node>, f: &mut dyn FnMut(P<Node>)) {
    f(node);
    node.for_each_child(&mut |c| {
        for_each_node(c, f);
        false
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    One,
    Two,
    Three,
}

struct Declared {
    class: Class,
    param: String,
    ret: String,
    note: String,
    decl_kind: String,
    decl_line: String,
}

fn decl_place(decl: P<Node>) -> String {
    let file = tsrs_ast::get_source_file_of_node(decl).unwrap();
    let text = file.text();
    let name = file.file_name();
    let name = name.rsplit('/').next().unwrap_or(name);
    format!("{name}:{}", line_of(text, start_of(text, decl)))
}

fn declared(checker: &mut Checker, call: P<Node>) -> Option<Declared> {
    let resolved = checker.get_resolved_signature_exported(call);
    let decl = resolved.declaration()?;
    // the signature of the declaration itself: its type parameters are still the declaration's own
    let sig = checker.get_signature_from_declaration_exported(decl);
    let params = sig.parameters();
    let ret = checker.get_return_type_of_signature_exported(sig);
    let ret_text = checker.type_to_string_exported(ret);
    let mut note = String::new();
    if sig.type_parameters().is_empty() {
        note.push_str("no type parameters; ");
    }
    let Some(&first) = params.first() else {
        return Some(Declared {
            class: Class::Three,
            param: "(no parameters)".into(),
            ret: ret_text,
            note: format!("{note}the signature has no parameter for the function"),
            decl_kind: format!("{:?}", decl.kind()),
            decl_line: decl_place(decl),
        });
    };
    let param = checker.get_type_of_symbol_exported(first);
    let param_text = checker.type_to_string_exported(param);
    let class = if param.flags().intersects(TypeFlags::TypeParameter) && param == ret {
        Class::One
    } else {
        let ps = checker.get_signatures_of_type_exported(param, SignatureKind::Call);
        let rs = checker.get_signatures_of_type_exported(ret, SignatureKind::Call);
        if ps.len() == 1 && rs.len() == 1 {
            let (p, r) = (ps[0], rs[0]);
            let (pp, rp) = (p.parameters(), r.parameters());
            let same = !pp.is_empty()
                && pp.len() == rp.len()
                && pp.iter().zip(rp.iter()).all(|(&a, &b)| {
                    let (ta, tb) = (checker.get_type_of_symbol_exported(a), checker.get_type_of_symbol_exported(b));
                    ta == tb
                });
            if !same {
                note.push_str(&format!("lists differ or empty ({} vs {}); ", pp.len(), rp.len()));
            }
            if same { Class::Two } else { Class::Three }
        } else {
            note.push_str(&format!("call signatures: param type {}, return type {}; ", ps.len(), rs.len()));
            Class::Three
        }
    };
    Some(Declared {
        class,
        param: param_text,
        ret: ret_text,
        note,
        decl_kind: format!("{:?}", decl.kind()),
        decl_line: decl_place(decl),
    })
}

fn main() {
    let dir = std::env::args().nth(1).expect("usage: w0-wrapper-declaration <dir>");
    let dir = std::fs::canonicalize(dir).unwrap();
    let cwd = dir.to_string_lossy().to_string();
    let fs: Arc<dyn FS> = Arc::new(bundled::wrap_fs(cachedvfs::from(osvfs::fs())));
    let host = ConfigHost { fs: Arc::clone(&fs), cwd: cwd.clone() };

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
    let options = config.compiler_options().map(|o| (*o).clone()).unwrap_or_default();
    config.parsed_config.compiler_options = Some(P::new(CompilerOptions { checkers: Some(1), ..options }));
    let compiler_host =
        tsrs_compiler::new_compiler_host(&cwd, fs, &bundled::default_lib_path(), None, None, None);
    let mut options = ProgramOptions::new(P::new(config), compiler_host);
    options.checker_regions = true;
    options.regions = Some(Arc::clone(&loaders));
    let program = tsrs_compiler::new_program(options);
    program.bind_source_files();
    eprintln!("load + bind: {:?}, files: {}", t_load.elapsed(), program.get_source_files().len());

    let mut checker = program.get_type_checker(&Context::default());
    let checker: &mut Checker = &mut checker;

    let mut times: Vec<Duration> = Vec::new();
    // holder name -> where it is declared, for the "uses" section
    let mut holders: HashMap<String, String> = HashMap::new();

    println!("== wrapper calls: file:line | callee | class | param type | return type | declared at | notes");
    for &file in program.get_source_files() {
        let name = file.file_name();
        if name.contains("/node_modules/") || name.starts_with("bundled:") || name.ends_with(".d.ts") {
            continue;
        }
        let text = file.text();
        for_each_node(file.as_node(), &mut |node| {
            if node.kind() != Kind::VariableDeclaration {
                return;
            }
            let Some(init) = node.initializer() else { return };
            let Some(binding) = node.name() else { return };
            if binding.kind() != Kind::Identifier {
                return;
            }
            let holder = text_of(text, binding);
            for call in spine(init) {
                let Some(&arg0) = call.arguments().first() else { continue };
                if !is_function_in_place(arg0) {
                    continue;
                }
                let t = Instant::now();
                let d = declared(checker, call);
                times.push(t.elapsed());
                let short = name.rsplit('/').next().unwrap_or(name);
                let line = line_of(text, start_of(text, node));
                let callee = spell_callee(text, call.expression().unwrap());
                holders.insert(holder.clone(), format!("{short}:{line}"));
                match d {
                    Some(d) => println!(
                        "{short}:{line} | {holder} = {callee} | class {:?} | {} | {} | {} {} | {}",
                        d.class,
                        squash(&d.param, 90),
                        squash(&d.ret, 90),
                        d.decl_kind,
                        d.decl_line,
                        d.note
                    ),
                    None => println!("{short}:{line} | {holder} = {callee} | no declaration on the resolved signature"),
                }
            }
        });
    }

    println!("\n== uses: a call whose callee is a holder above: what the checker says it reaches");
    for &file in program.get_source_files() {
        let name = file.file_name();
        if name.contains("/node_modules/") || name.starts_with("bundled:") || name.ends_with(".d.ts") {
            continue;
        }
        let text = file.text();
        for_each_node(file.as_node(), &mut |node| {
            if node.kind() != Kind::CallExpression {
                return;
            }
            let callee = node.expression().unwrap();
            if callee.kind() != Kind::Identifier {
                return;
            }
            let who = text_of(text, callee);
            if !holders.contains_key(&who) {
                return;
            }
            let resolved = checker.get_resolved_signature_exported(node);
            let short = name.rsplit('/').next().unwrap_or(name);
            let line = line_of(text, start_of(text, node));
            let reaches = match resolved.declaration() {
                Some(decl) => format!("{:?} at {}", decl.kind(), decl_place(decl)),
                None => "no declaration".into(),
            };
            // the symbol path, as `sem` falls back to
            let symbol = checker.get_symbol_at_location_exported(callee).map(|s| {
                let alias = s.flags().intersects(SymbolFlags::Alias);
                format!("symbol flags alias={alias}")
            });
            println!("{short}:{line} | {who}() | {reaches} | {}", symbol.unwrap_or_default());
        });
    }

    let total: Duration = times.iter().sum();
    if !times.is_empty() {
        let first = times[0];
        let max = times.iter().max().unwrap();
        println!(
            "\n== time: {} calls, first {:?}, max {:?}, total {:?}, mean {:?}",
            times.len(),
            first,
            max,
            total,
            total / times.len() as u32
        );
    }
}
