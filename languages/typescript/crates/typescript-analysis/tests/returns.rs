//! What a call's value is (TC6 step 4, `docs/03-typescript/12-context-layer/10-tc6-return-values.md` §4): the cases that are not rows of the policy table, on
//! `tests/fixtures/returns`.

mod common;

use std::path::Path;

use common::{STYLE, call_graph, edges_as_text, tests_dir};
use typescript_analysis::{Cancel, Entry, Options, Project};

const FILE: &str = "src/main.ts";

fn edges(entry: &str) -> Vec<String> {
    let root = tests_dir().join("fixtures/returns");
    let project = Project::open(&root, Path::new(FILE)).unwrap();
    let graph = call_graph(
        &project,
        FILE,
        &Entry::Def {
            qualname: entry,
            occurrence: 0,
        },
        &Options::new(STYLE),
        &Cancel::new(),
    )
    .unwrap();
    edges_as_text(&graph, &root)
}

/// `build(3)()`: `build` returns `build(n - 1)` or `leaf`. Its own context is asked for while it is being walked, which answers "nothing yet" (data), so the
/// value is `leaf` and **closed**: nothing unresolved is left beside the edge. With "nothing yet" read as unknown the value would be open, and the engine's
/// `no_declaration` would stay (the test that catches `Lang::pending` answering unknown).
#[test]
fn a_function_that_returns_a_call_of_itself_is_what_it_returns_otherwise() {
    let found = edges("throughRecursion");
    assert!(
        found
            .iter()
            .any(|edge| edge.starts_with("throughRecursion | build(3) | call leaf")),
        "{found:#?}"
    );
    assert!(
        !found.iter().any(|edge| edge.contains("unresolved")),
        "{found:#?}"
    );
}

/// `let x: any = f; x = x(); x();`: the callee of the call is `x`, which holds the call's own result. The site is asked for while it is being resolved, which
/// reads as "nothing yet" (data) for that read; the rounds of the body's variables then settle `x` as `f` and what `f` returns, `leaf`.
#[test]
fn a_variable_whose_value_is_a_call_of_itself_is_settled_by_the_rounds() {
    let found = edges("selfCall");
    let calls = |site: &str| -> Vec<&String> {
        found
            .iter()
            .filter(|edge| edge.starts_with(&format!("selfCall | {site} | call")))
            .collect()
    };
    let names: Vec<String> = calls("x")
        .iter()
        .map(|edge| edge.rsplit(' ').next().unwrap().to_owned())
        .collect();
    assert!(names.iter().any(|name| name == "f"), "{found:#?}");
    assert!(names.iter().any(|name| name == "leaf"), "{found:#?}");
}

/// Two expressions read `pair()`'s value; both members are found, and the site is one edge.
#[test]
fn a_call_read_from_two_places_is_one_site() {
    let found = edges("twice");
    assert_eq!(
        found
            .iter()
            .filter(|edge| edge.contains("| pair |"))
            .count(),
        2,
        "{found:#?}"
    );
    assert_eq!(
        found
            .iter()
            .filter(|edge| edge.contains("| first | call leaf"))
            .count()
            + found
                .iter()
                .filter(|edge| edge.contains("| second | call leaf"))
                .count(),
        2,
        "{found:#?}"
    );
}

/// `boxed(leaf).f()`: `x` reaches nothing but `return { f: x }`, so only a returned expression being a sink of `relevance` keeps `x` in the key; without it
/// `x` is unknown in every key and `f` is not found (the test that catches a dropped sink).
#[test]
fn a_parameter_that_only_reaches_a_return_is_in_the_key() {
    let found = edges("throughBox");
    assert!(
        found
            .iter()
            .any(|edge| edge.starts_with("throughBox | boxed(leaf).f | call leaf")),
        "{found:#?}"
    );
}

/// `member({ f: leaf })()`: the parameter reaches only `return o.f`.
#[test]
fn a_member_of_a_parameter_that_is_only_returned_is_in_the_key() {
    let found = edges("throughMember");
    assert!(
        found
            .iter()
            .any(|edge| edge.starts_with("throughMember | member({ f: leaf }) | call leaf")),
        "{found:#?}"
    );
}

/// `ident(leaf)()` with `const ident = (x) => x`: the arrow's body is an expression, with no `return` statement.
#[test]
fn an_arrow_whose_body_is_its_parameter_returns_the_argument() {
    let found = edges("throughArrow");
    assert!(
        found
            .iter()
            .any(|edge| edge.starts_with("throughArrow | ident(leaf) | call leaf")),
        "{found:#?}"
    );
}

/// `pick(true, leaf, leaf)()`: both branches of `c ? x : other` are returned.
#[test]
fn a_conditional_return_reaches_both_branches() {
    let found = edges("throughConditional");
    assert!(
        found
            .iter()
            .any(|edge| edge.starts_with("throughConditional | pick(true, leaf, leaf) | call leaf")),
        "{found:#?}"
    );
}

/// `orElse(leaf, leaf)()`: `x ?? other` returns either.
#[test]
fn a_coalesce_return_reaches_both_operands() {
    let found = edges("throughCoalesce");
    assert!(
        found
            .iter()
            .any(|edge| edge.starts_with("throughCoalesce | orElse(leaf, leaf) | call leaf")),
        "{found:#?}"
    );
}
