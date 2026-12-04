//! W0 spike B: for every member call whose target is a signature without a body, print what `provide_implementations` lists.
//!
//! usage: w0-implementations <project dir containing tsconfig.json>
//! Phase 1 (checker): find the member calls. Phase 2 (language service): ask, twice. Phase 3 (checker): for a call with no answer, the contextual
//! type of every object literal that has a property of the member's name.

use std::sync::Arc;
use std::time::Instant;

use tsrs_ast::{Kind, Node, SourceFile};
use tsrs_checker::{Checker, ContextFlags};
use tsrs_compiler::{ProgramOptions, ProgramRegions};
use tsrs_core::arena::Region;
use tsrs_core::context::Context;
use tsrs_core::{CompilerOptions, P};
use tsrs_ls::autoimport::{ProjectID, Registry};
use tsrs_ls::lsconv::{self, Converters, compute_lsp_line_starts};
use tsrs_ls::lsutil::{UserPreferences, new_default_user_preferences};
use tsrs_ls::sourcemap::ECMALineInfo;
use tsrs_ls::{Host, new_language_service};
use tsrs_lsproto as lsproto;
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

struct LsHost {
    fs: Arc<dyn FS>,
    converters: Arc<Converters>,
}

impl Host for LsHost {
    fn use_case_sensitive_file_names(&self) -> bool {
        true
    }
    fn read_file(&self, path: &str) -> Option<String> {
        self.fs.read_file(path)
    }
    fn converters(&self) -> Arc<Converters> {
        Arc::clone(&self.converters)
    }
    fn get_preferences(&self, _active_file: &str) -> UserPreferences {
        new_default_user_preferences()
    }
    fn get_ecma_line_info(&self, _file_name: &str) -> Option<Arc<ECMALineInfo>> {
        None
    }
    fn auto_import_registry(&self) -> Option<Arc<Registry>> {
        None
    }
    fn read_directory(&self, _: &str, _: &str, _: &[String], _: &[String], _: &[String], _: usize) -> Vec<String> {
        Vec::new()
    }
    fn get_directories(&self, _path: &str) -> Vec<String> {
        Vec::new()
    }
    fn directory_exists(&self, path: &str) -> bool {
        self.fs.directory_exists(path)
    }
    fn file_exists(&self, path: &str) -> bool {
        self.fs.file_exists(path)
    }
}

fn start_of(text: &str, node: P<Node>) -> usize {
    let pos = node.pos().source_offset().unwrap_or(0);
    tsrs_scanner::skip_trivia(text, pos) as usize
}

fn end_of(node: P<Node>) -> usize {
    node.end().source_offset().unwrap_or(0) as usize
}

fn text_of(text: &str, node: P<Node>) -> String {
    text.get(start_of(text, node)..end_of(node)).unwrap_or("?").to_string()
}

fn line_starts(text: &str) -> Vec<usize> {
    let mut v = vec![0];
    for (i, b) in text.bytes().enumerate() {
        if b == b'\n' {
            v.push(i + 1);
        }
    }
    v
}

fn position_of(text: &str, offset: usize) -> (u32, u32) {
    let starts = line_starts(text);
    let line = starts.partition_point(|&s| s <= offset) - 1;
    (line as u32, (offset - starts[line]) as u32)
}

fn offset_of(text: &str, line: u32, character: u32) -> usize {
    line_starts(text)[line as usize] + character as usize
}

fn for_each_node(node: P<Node>, f: &mut dyn FnMut(P<Node>)) {
    f(node);
    node.for_each_child(&mut |c| {
        for_each_node(c, f);
        false
    });
}

/// The deepest node whose own text contains `offset`, with its parent's and grandparent's kinds.
fn node_kind_at(file: P<SourceFile>, offset: usize) -> String {
    let text = file.text();
    let mut best: Option<P<Node>> = None;
    for_each_node(file.as_node(), &mut |n| {
        if start_of(text, n) <= offset && offset < end_of(n) {
            best = Some(n);
        }
    });
    match best {
        Some(n) => {
            let p = n.parent().map(|p| format!("{:?}", p.kind())).unwrap_or_default();
            let g = n.parent().and_then(|p| p.parent()).map(|g| format!("{:?}", g.kind())).unwrap_or_default();
            format!("{:?} < {p} < {g}", n.kind())
        }
        None => "?".into(),
    }
}

struct Site {
    file: String,
    name: String,
    offset: usize,
    line: usize,
    decl: String,
}

fn is_project_file(name: &str) -> bool {
    !(name.contains("/node_modules/") || name.starts_with("bundled:") || name.ends_with(".d.ts"))
}

fn short(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

fn main() {
    let dir = std::env::args().nth(1).expect("usage: w0-implementations <dir>");
    let dir = std::fs::canonicalize(dir).unwrap();
    let cwd = dir.to_string_lossy().to_string();
    let fs: Arc<dyn FS> = Arc::new(bundled::wrap_fs(cachedvfs::from(osvfs::fs())));
    let host = ConfigHost { fs: Arc::clone(&fs), cwd: cwd.clone() };

    let region = Region::new_scratch(1 << 20);
    let _scope = region.enter();
    let loaders = Arc::new(ProgramRegions::default());
    let config_name = format!("{cwd}/tsconfig.json");
    let (config, _diagnostics) =
        tsrs_tsoptions::get_parsed_command_line_of_config_file(&config_name, None, None, &host, None);
    let mut config = config.expect("config");
    let options = config.compiler_options().map(|o| (*o).clone()).unwrap_or_default();
    config.parsed_config.compiler_options = Some(P::new(CompilerOptions { checkers: Some(1), ..options }));
    let compiler_host =
        tsrs_compiler::new_compiler_host(&cwd, Arc::clone(&fs), &bundled::default_lib_path(), None, None, None);
    let mut options = ProgramOptions::new(P::new(config), compiler_host);
    options.checker_regions = true;
    options.regions = Some(Arc::clone(&loaders));
    let program = tsrs_compiler::new_program(options);
    program.bind_source_files();

    // phase 1: the member calls whose target has no body
    let mut sites: Vec<Site> = Vec::new();
    {
        let mut checker = program.get_type_checker(&tsrs_compiler::Context::default());
        let checker: &mut Checker = &mut checker;
        for &file in program.get_source_files() {
            let name = file.file_name();
            if !is_project_file(name) {
                continue;
            }
            let text = file.text();
            for_each_node(file.as_node(), &mut |node| {
                if node.kind() != Kind::CallExpression {
                    return;
                }
                let callee = node.expression().unwrap();
                if callee.kind() != Kind::PropertyAccessExpression {
                    return;
                }
                let Some(decl) = checker.get_resolved_signature_exported(node).declaration() else { return };
                let bodiless = match decl.kind() {
                    Kind::MethodSignature => true,
                    Kind::FunctionType => decl.parent().is_some_and(|p| p.kind() == Kind::PropertySignature),
                    _ => false,
                };
                if !bodiless {
                    return;
                }
                let decl_file = tsrs_ast::get_source_file_of_node(decl).unwrap();
                if !is_project_file(decl_file.file_name()) {
                    return;
                }
                let Some(member) = callee.name() else { return };
                let offset = start_of(text, member);
                let (line, _) = position_of(text, offset);
                sites.push(Site {
                    file: name.to_string(),
                    name: text_of(text, callee),
                    offset,
                    line: line as usize + 1,
                    decl: format!("{:?}", decl.kind()),
                });
            });
        }
    }
    eprintln!("member calls on a signature without a body: {}", sites.len());

    // phase 2: the language service
    let fs_for_lines = Arc::clone(&fs);
    let converters = lsconv::new_converters(lsproto::PositionEncodingKind::UTF8, move |name| {
        fs_for_lines.read_file(name).map(|t| compute_lsp_line_starts(&t))
    });
    let first_file = sites.first().map(|s| s.file.clone()).unwrap_or_default();
    let service = new_language_service(
        ProjectID(config_name.clone()),
        program,
        Arc::new(LsHost { fs: Arc::clone(&fs), converters }),
        &first_file,
    );
    let ctx = Context::background();
    let mut not_found: Vec<usize> = Vec::new();
    println!("== member call | declaration of the target | implementations (file:line kind) | first/second run");
    for (i, site) in sites.iter().enumerate() {
        let file = program.get_source_file(&site.file).unwrap();
        let (line, character) = position_of(file.text(), site.offset);
        let mut runs: Vec<(Vec<String>, std::time::Duration)> = Vec::new();
        for _ in 0..2 {
            let params = lsproto::ImplementationParams {
                text_document: lsproto::TextDocumentIdentifier {
                    uri: lsproto::DocumentUri(format!("file://{}", site.file)),
                },
                position: lsproto::Position { line, character },
                ..Default::default()
            };
            let t = Instant::now();
            let response = service.provide_implementations(&ctx, &params, None);
            let spent = t.elapsed();
            let mut found = Vec::new();
            match response {
                Ok(r) => {
                    let mut locations = r.locations.unwrap_or_default();
                    if let Some(l) = r.location {
                        locations.push(l);
                    }
                    for l in locations {
                        let name = l.uri.file_name();
                        let Some(f) = program.get_source_file(&name) else {
                            found.push(format!("{name} (not in program)"));
                            continue;
                        };
                        let offset = offset_of(f.text(), l.range.start.line, l.range.start.character);
                        found.push(format!(
                            "{}:{} {}",
                            short(&name),
                            l.range.start.line + 1,
                            node_kind_at(f, offset)
                        ));
                    }
                }
                Err(e) => found.push(format!("error: {e:?}")),
            }
            runs.push((found, spent));
        }
        let same = runs[0].0 == runs[1].0;
        let (found, t0) = (&runs[0].0, runs[0].1);
        println!(
            "{}:{} {} | {} | {} | {:?} then {:?}, same list and order: {same}",
            short(&site.file),
            site.line,
            site.name,
            site.decl,
            if found.is_empty() { "NOT FOUND".to_string() } else { found.join(" ; ") },
            t0,
            runs[1].1
        );
        if found.is_empty() {
            not_found.push(i);
        }
    }

    // phase 3: the contextual type of an object literal that has a property of the member's name
    println!("\n== for a call with nothing found: the object literals that have a property of that name, and the checker's contextual type");
    let mut checker = program.get_type_checker(&tsrs_compiler::Context::default());
    let checker: &mut Checker = &mut checker;
    for &i in &not_found {
        let site = &sites[i];
        let member = site.name.rsplit('.').next().unwrap_or("").to_string();
        for &file in program.get_source_files() {
            let name = file.file_name();
            if !is_project_file(name) {
                continue;
            }
            let text = file.text();
            for_each_node(file.as_node(), &mut |node| {
                if node.kind() != Kind::ObjectLiteralExpression {
                    return;
                }
                let has = node.properties().iter().any(|p| {
                    p.name().is_some_and(|n| text_of(text, n) == member)
                });
                if !has {
                    return;
                }
                let line = position_of(text, start_of(text, node)).0 + 1;
                let ctx_type = checker
                    .get_contextual_type_exported(node, ContextFlags::None)
                    .map(|t| checker.type_to_string_exported(t))
                    .unwrap_or_else(|| "none".into());
                println!(
                    "{}:{} {} | literal at {}:{line} | contextual type: {}",
                    short(&site.file),
                    site.line,
                    site.name,
                    short(name),
                    ctx_type
                );
            });
        }
    }
}
