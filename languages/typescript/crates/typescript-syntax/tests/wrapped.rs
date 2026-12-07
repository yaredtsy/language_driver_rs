//! W1 (D76-D80): the wrapped fixtures against the outline written by hand from `08-w1-the-outline.md` §5 **before** any snapshot was blessed
//! (the snapshot format does not print `wrappers`, so they are pinned here), and `former_names` against a kept copy of the outline the code
//! before W1 gave for every fixture.

use analyzer_testkit::syntax::format_outline;
use typescript_syntax::{Def, Dialect, MarkerStyle, Outline, Placement, former_names, outline};

const STYLE: MarkerStyle<'static> = MarkerStyle {
    label: "ID",
    placement: Placement::Docstring,
};

/// One line per def, indented by its parent chain: kind, qualname, `wrappers`, marker.
fn shape(o: &Outline) -> String {
    let mut out = String::new();
    for d in &o.defs {
        let depth = std::iter::successors(d.parent, |&p| o.defs[p].parent).count();
        out.push_str(&"  ".repeat(depth));
        out.push_str(&format!("{:?} {}", d.kind, d.qualname));
        if !d.wrappers.is_empty() {
            out.push_str(&format!(" wrappers={}", d.wrappers.join(">")));
        }
        if let Some(m) = &d.marker {
            out.push_str(&format!(" marker={m}"));
        }
        out.push('\n');
    }
    out
}

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn the_ts_fixture_has_the_outline_of_the_plan() {
    let want = "\
Function run
Function a wrappers=wrap
Function b wrappers=ns.fn
Function c wrappers=ns.gen
Function d wrappers=wrap
Function withOptions wrappers=wrapWith
Function withTypes wrappers=create
Function expression wrappers=wrap
Function deferred wrappers=wrap
Function m1 wrappers=wrap
Function m2 wrappers=wrap
Function x wrappers=wrap
  Function x.<locals>.e wrappers=wrap
Function outer
  Function outer.<locals>.f wrappers=wrap
Function y wrappers=wrap
  Function y.<locals>.inner
  Function y.<locals>.arrow
Function Panel
  Function Panel.<locals>.pick.<locals>.fmt
Function Marked
  Function Marked.<locals>.pick wrappers=useCallback marker=pick-1
    Function Marked.<locals>.pick.<locals>.fmt
Function sel wrappers=useCallback marker=sel-1
Function marked wrappers=wrap marker=wrapped-1
Method api.load
  Function api.load.<locals>.h
Method api2.load wrappers=wrap
Method tree.tasks.update wrappers=wrap
Class C
  Method C.handle wrappers=wrap
Function named
Function awaiting
Function locals
Function s wrappers=a.pipe>ns.map
";
    // the last line: `a.pipe(ns.map((x) => run(x)))` was no shape at W1 (08 §5) and is one since D88 (a wrapper inside a wrapper)
    let text = read("tests/fixtures/ts/wrapped.ts");
    assert_eq!(shape(&outline(&text, Dialect::Ts, STYLE)), want);
}

#[test]
fn the_tsx_fixture_has_the_outline_of_the_plan() {
    let want = "\
Function Fwd wrappers=forwardRef
Function Page wrappers=lazy
Function Qualified wrappers=React.forwardRef
Function Panel
  Function Panel.<locals>.Row wrappers=memo
";
    let text = read("tests/fixtures/tsx/wrapped.tsx");
    assert_eq!(shape(&outline(&text, Dialect::Tsx, STYLE)), want);
}

#[test]
fn the_js_fixture_has_the_outline_of_the_plan() {
    let want = "Function t wrappers=wrap\n";
    let text = read("tests/fixtures/js/wrapped.js");
    assert_eq!(shape(&outline(&text, Dialect::Js, STYLE)), want);
}

/// The outline the code before W1 gave: the defs `former_names` lists, each with its former qualname and parent (an index into the shorter list).
fn old_outline(text: &str, dialect: Dialect) -> Outline {
    let new = outline(text, dialect, STYLE);
    let former = former_names(text, dialect, STYLE);
    // the entries are the defs the code before W1 had: not a wrapped def (D76), not a member written in place (D87), in order
    let plain: Vec<usize> = former.iter().map(|f| f.def).collect();
    assert!(
        plain.windows(2).all(|w| w[0] < w[1])
            && plain.iter().all(|&i| new.defs[i].wrappers.is_empty()),
        "former_names lists defs in order, none of them wrapped"
    );
    let at = |new_index: usize| plain.iter().position(|&i| i == new_index);
    let mut old = new.clone();
    old.defs = former
        .iter()
        .map(|f| {
            let mut d: Def = new.defs[f.def].clone();
            d.qualname = f.qualname.clone();
            d.parent = f
                .parent
                .map(|p| at(p).expect("a former parent is a former def"));
            d
        })
        .collect();
    old
}

/// The set is frozen at W1 (and W1c steps 1 and 2, which added `members_in_place` and `nested_wrappers`): only the code before W1 could write a `former/` file, so a fixture added later has none and is not in it. Each file
/// names its fixture (`former/<dir>/<fixture>.outline`).
#[test]
fn former_names_give_the_old_outline() {
    let mut checked = 0;
    for (dir, dialect) in [
        ("ts", Dialect::Ts),
        ("tsx", Dialect::Tsx),
        ("js", Dialect::Js),
        ("jsx", Dialect::Jsx),
    ] {
        let mut names: Vec<_> = std::fs::read_dir(format!("tests/snapshots/former/{dir}"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        for file in names {
            let name = file.strip_suffix(".outline").expect("a .outline file");
            let text = read(&format!("tests/fixtures/{dir}/{name}"));
            let want = read(&format!("tests/snapshots/former/{dir}/{file}"));
            let got = format_outline(&old_outline(&text, dialect));
            assert_eq!(
                got, want,
                "{dir}/{name}: the former names are not the old outline"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 55, "the frozen set has 55 files");
}

/// W1c step 2 (D88): the outline of `nested_wrappers` written by hand before the code, `wrappers` outermost first.
#[test]
fn the_nested_fixtures_have_the_outline_of_the_plan() {
    let ts = "\
Function run
Interface S
  Method S.inc
Function s wrappers=create>mw>inner
  Method s.<locals>.inc
Function C wrappers=memo>forwardRef
Function L wrappers=mw>inner
  Function L.<locals>.h
Function w wrappers=wrap
Function f
Function qm wrappers=mw>inner marker=marked
Class C2
  Method C2.handle wrappers=mw>inner
Function make
  Method make.<locals>.run wrappers=mw>inner
";
    let text = read("tests/fixtures/ts/nested_wrappers.ts");
    assert_eq!(shape(&outline(&text, Dialect::Ts, STYLE)), ts);
    let js = "\
Function s wrappers=create>mw>inner
  Method s.<locals>.inc
Function C wrappers=memo>forwardRef
Function w wrappers=wrap
Function make
  Method make.<locals>.run wrappers=mw>inner
";
    let text = read("tests/fixtures/js/nested_wrappers.js");
    assert_eq!(shape(&outline(&text, Dialect::Js, STYLE)), js);
}
