//! Return values in the solver (docs/02-tree-rules/09-return-values.md §8): a toy language whose functions return sets of names.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use super::engine::{Event, same_sites};
use super::tests::toy_info;
use super::*;
use crate::graph::StableDef;

/// One line of a function's body.
#[derive(Clone, Copy, Debug)]
enum Line {
    /// `call g`: a site to `g`.
    Call(&'static str),
    /// `return g`: the function `g` is in the value.
    Ret(&'static str),
    /// `return v`: a literal that is not a function.
    Val(&'static str),
    /// `return what g returns`: asks `g`.
    RetOf(&'static str),
    /// `call what g returns`: asks `g`; one site, a target for each function in the value (no target when the value is empty).
    CallOf(&'static str),
    /// `return what each of what g returns returns`: asks `g`, then each function in its value. What is asked depends on a value.
    Each(&'static str),
    /// Asks `g` and returns its value and one new name: the value of a function that asks itself grows for ever.
    Grow(&'static str),
}

/// A value: a set of names, or "wide" (the widest). Empty is "nothing yet".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Val {
    names: BTreeSet<String>,
    wide: bool,
}

impl Val {
    fn of(names: &[&str]) -> Val {
        Val {
            names: names.iter().map(|n| (*n).to_owned()).collect(),
            wide: false,
        }
    }

    fn join(&mut self, other: &Val) {
        self.names.extend(other.names.iter().cloned());
        self.wide |= other.wide;
    }
}

struct Vals {
    program: BTreeMap<&'static str, Vec<Line>>,
    walks: RefCell<Vec<&'static str>>,
    /// The sum of what `count` was given.
    counted: Cell<u32>,
}

impl Vals {
    fn new(program: &[(&'static str, Vec<Line>)]) -> Vals {
        Vals {
            program: program.iter().cloned().collect(),
            walks: RefCell::new(Vec::new()),
            counted: Cell::new(0),
        }
    }

    fn walked(&self) -> Vec<&'static str> {
        self.walks.borrow().clone()
    }

    /// The functions a value holds (a name that is not a function is skipped).
    fn functions(&self, v: &Val) -> Vec<&'static str> {
        v.names
            .iter()
            .filter_map(|n| self.program.get_key_value(n.as_str()).map(|(k, _)| *k))
            .collect()
    }
}

impl Lang for Vals {
    const BASIS: Basis = Basis::Type;
    type Func = &'static str;
    type Key = ();
    type Ret = Val;
    type Counts = u32;

    fn describe(&self, f: &'static str) -> DefInfo {
        toy_info(f)
    }

    fn digest(&self, _: &()) -> [u8; 16] {
        [0; 16]
    }

    fn pending(&self) -> Val {
        Val::default()
    }

    fn widest(&self) -> Val {
        Val {
            names: BTreeSet::new(),
            wide: true,
        }
    }

    fn count(&self, counts: &u32) {
        self.counted.set(self.counted.get() + counts);
    }

    fn walk(&self, f: &'static str, _: &(), ask: &dyn Ask<Self>, _: &Cancel) -> Summary<Self> {
        self.walks.borrow_mut().push(f);
        let mut sites = Vec::new();
        let mut ret = Val::default();
        // `None` is a callee that was cut: the toy treats it as unknown, which is the widest value
        let asked = |g: &'static str| ask.returns(g, &()).unwrap_or_else(|| self.widest());
        for (i, line) in self.program[f].iter().enumerate() {
            let at = Site::at(i as u32);
            match *line {
                Line::Call(g) => sites.push(SiteCalls::new(at, vec![Target::Call(g, ())])),
                Line::Ret(g) | Line::Val(g) => {
                    ret.names.insert(g.to_owned());
                }
                Line::RetOf(g) => ret.join(&asked(g)),
                Line::CallOf(g) => {
                    let v = asked(g);
                    let mut targets: Vec<Target<Self>> = self
                        .functions(&v)
                        .into_iter()
                        .map(|c| Target::Call(c, ()))
                        .collect();
                    if v.wide {
                        targets.push(Target::Unresolved(Reason::new("wide")));
                    }
                    sites.push(SiteCalls::new(at, targets));
                }
                Line::Each(g) => {
                    let v = asked(g);
                    for h in self.functions(&v) {
                        ret.join(&asked(h));
                    }
                    ret.wide |= v.wide;
                }
                Line::Grow(g) => {
                    let v = asked(g);
                    ret.names.insert(format!("x{}", v.names.len()));
                    ret.join(&v);
                }
            }
        }
        Summary::new(sites, ret, 1)
    }
}

use Line::*;

fn solver(program: &[(&'static str, Vec<Line>)]) -> Solver<Vals> {
    Solver::new(Vals::new(program), Limits::default())
}

fn run(program: &[(&'static str, Vec<Line>)], entry: &'static str) -> (Solver<Vals>, Graph) {
    let mut s = solver(program);
    let g = s.graph(&[(entry, ())], &Cancel::new());
    (s, g)
}

fn value_of(s: &mut Solver<Vals>, f: &'static str) -> Val {
    s.summary(f, &(), &Cancel::new()).returns.clone()
}

fn status_of(g: &Graph, f: &str) -> Status {
    g.context(&ContextId::of(StableDef::Marked(f.to_owned())))
        .unwrap_or_else(|| panic!("no context {f}"))
        .status
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// `r0 → r1 → … → r(n-1) → r0`: each returns itself and what the next returns, and calls what the next returns.
fn ring(n: usize) -> Vec<(&'static str, Vec<Line>)> {
    let names: Vec<&'static str> = (0..n).map(|i| leak(format!("r{i}"))).collect();
    (0..n)
        .map(|i| {
            let next = names[(i + 1) % n];
            (names[i], vec![Ret(names[i]), RetOf(next), CallOf(next)])
        })
        .collect()
}

#[test]
fn a_callee_asked_mid_walk_is_walked_once() {
    let program = [("a", vec![RetOf("b"), RetOf("b")]), ("b", vec![Val("v")])];
    let (mut s, g) = run(&program, "a");
    assert_eq!(s.lang().walked(), ["a", "b"]);
    assert_eq!(value_of(&mut s, "a"), Val::of(&["v"]));
    assert_eq!((g.stats.walks, g.stats.value_walks), (2, 1));
    assert_eq!(
        s.lang().counted.get(),
        1,
        "`b` was walked for its value and is not drawn"
    );
}

#[test]
fn a_ring_gives_the_same_values_and_sites_from_every_entry() {
    for n in [2, 3, 9] {
        let program = ring(n);
        let all: Vec<&str> = program.iter().map(|(f, _)| *f).collect();
        let mut seen: Vec<Vec<(Val, Vec<String>)>> = Vec::new();
        for (entry, _) in &program {
            let (mut s, _) = run(&program, entry);
            let mut row = Vec::new();
            for f in &all {
                let summary = s.summary(f, &(), &Cancel::new());
                let targets: Vec<String> = summary.sites[0]
                    .targets
                    .iter()
                    .map(|t| match t {
                        Target::Call(c, ()) => (*c).to_owned(),
                        _ => "other".to_owned(),
                    })
                    .collect();
                row.push((summary.returns.clone(), targets));
            }
            seen.push(row);
        }
        for row in &seen {
            for (value, targets) in row {
                assert_eq!(*value, Val::of(&all), "ring of {n}");
                let mut sorted = all.clone();
                sorted.sort_unstable();
                assert_eq!(targets, &sorted, "ring of {n}");
            }
        }
        assert!(seen.windows(2).all(|w| w[0] == w[1]), "ring of {n}");
    }
}

#[test]
fn nothing_of_a_group_is_in_the_memo_before_it_is_final() {
    let (s, _) = run(&ring(3), "r0");
    let trace = s.trace.borrow().clone();
    let last_walk = trace.iter().rposition(|e| *e == Event::Walk).unwrap();
    let first_memo = trace.iter().position(|e| *e == Event::Memo).unwrap();
    assert!(first_memo > last_walk, "{trace:?}");
    assert_eq!(trace.iter().filter(|e| **e == Event::Memo).count(), 3);
    // the group was walked again after its members were first met: that is what a too early memo entry would be reused in
    assert!(
        trace.iter().filter(|e| **e == Event::Walk).count() > 3,
        "{trace:?}"
    );
}

#[test]
fn a_walk_is_a_head_only_when_its_own_depth_was_read_else_it_is_final() {
    // `a` reads only a finished context: walked once, no rounds
    let (s, _) = run(&[("a", vec![RetOf("b")]), ("b", vec![Val("v")])], "a");
    assert_eq!(s.lang().walked(), ["a", "b"]);
    // `a` reads its own depth: one more walk, to see nothing change
    let (s, _) = run(&[("a", vec![RetOf("a"), Val("v")])], "a");
    assert_eq!(s.lang().walked(), ["a", "a"]);
    // `b` reads a depth below its own and waits; `a` is the head and walks the pair
    let (s, _) = run(
        &[("a", vec![RetOf("b"), Val("v")]), ("b", vec![RetOf("a")])],
        "a",
    );
    assert_eq!(s.lang().walked(), ["a", "b", "a", "b", "a", "b"]);
}

#[test]
fn a_join_is_a_context_asked_only_once_a_value_has_grown() {
    let program = [
        ("a", vec![RetOf("b"), Val("c"), Call("b")]),
        ("b", vec![Each("a"), Call("c")]),
        ("c", vec![RetOf("b"), Val("z")]),
    ];
    let (mut s, g) = run(&program, "a");
    // `c` is asked by `b` in round 1, once `a` returns it, and is a member from round 2 on
    assert_eq!(
        s.lang().walked(),
        ["a", "b", "a", "b", "c", "a", "b", "c", "a", "b", "c"]
    );
    assert_eq!(value_of(&mut s, "a"), Val::of(&["c", "z"]));
    assert_eq!(value_of(&mut s, "b"), Val::of(&["z"]));
    assert_eq!(value_of(&mut s, "c"), Val::of(&["z"]));
    assert_eq!(
        s.lang().counted.get(),
        3,
        "one count for each context drawn"
    );
    assert_eq!(g.stats.walks, 11);
}

#[test]
fn a_merge_is_a_group_that_reads_a_context_running_below_its_head() {
    let program = [
        ("a", vec![RetOf("b"), Val("p"), Call("b")]),
        ("b", vec![Each("c"), Val("a"), Call("c")]),
        ("c", vec![RetOf("b")]),
    ];
    let (mut s, _) = run(&program, "a");
    // `b` heads {b, c}; in round 2 it reads `a`, running below it: its rounds stop and `a` walks the three
    assert_eq!(&s.lang().walked()[..6], ["a", "b", "c", "b", "c", "b"]);
    let trace = s.trace.borrow().clone();
    let last_walk = trace.iter().rposition(|e| *e == Event::Walk).unwrap();
    let first_memo = trace.iter().position(|e| *e == Event::Memo).unwrap();
    assert!(
        first_memo > last_walk,
        "the inner group was not final alone"
    );
    assert_eq!(
        s.lang().counted.get(),
        3,
        "a merged walk counts nothing, each context drawn once"
    );
    for f in ["a", "b", "c"] {
        assert_eq!(value_of(&mut s, f), Val::of(&["a", "p"]), "{f}");
    }
}

#[test]
fn a_group_walked_in_three_rounds_counts_once_for_each_member() {
    let (s, g) = run(&ring(3), "r0");
    assert!(g.stats.walks > 6, "{}", g.stats.walks);
    assert_eq!(s.lang().counted.get(), 3);
}

/// §5.1: what is counted is what is drawn.
#[test]
fn a_context_is_counted_where_it_is_drawn_and_not_where_it_is_only_asked() {
    // the value `a` asks is two calls deep: `b`, which asks `c`
    let program = [
        ("a", vec![Call("b"), RetOf("b")]),
        ("b", vec![Call("c"), RetOf("c")]),
        ("c", vec![Val("v")]),
    ];
    let depth_1 = Budget::new(Some(1), None);
    let mut s = solver(&program);
    let g = s.graph_within(&[Start::Call("a", ())], &depth_1, &Cancel::new());
    assert_eq!((g.stats.walks, g.stats.value_walks), (3, 2));
    assert_eq!(status_of(&g, "b"), Status::Frontier);
    assert_eq!(s.lang().counted.get(), 1, "the entry alone is drawn");
    // the same solver, whole: nothing is walked, and each context drawn is counted
    let g = s.graph(&[("a", ())], &Cancel::new());
    assert_eq!(g.stats.walks, 0);
    assert_eq!(s.lang().counted.get(), 1 + 3);
    // `summary` draws nothing
    s.summary("c", &(), &Cancel::new());
    assert_eq!(s.lang().counted.get(), 4);
    let mut alone = solver(&program);
    alone.summary("a", &(), &Cancel::new());
    assert_eq!(alone.lang().walked(), ["a", "b", "c"]);
    assert_eq!(alone.lang().counted.get(), 0);

    // whole, on a new solver
    let (s, _) = run(&program, "a");
    assert_eq!(s.lang().counted.get(), 3);

    // stopped before its walk by a limit: `b` is in the memo (walked for `a`) and is not drawn from it
    let mut s = Solver::new(Vals::new(&program), Limits::new(u32::MAX, Some(1)));
    let g = s.graph(&[("a", ())], &Cancel::new());
    assert_eq!(status_of(&g, "b"), Status::Incomplete(Cut::MaxDepth));
    assert_eq!(s.lang().counted.get(), 1);
}

#[test]
fn a_value_walk_counts_toward_max_contexts_and_not_toward_the_budget() {
    // the limit: `a`, then `b` for its value (2 walks); `c` is past it
    let program = [
        ("a", vec![RetOf("b"), RetOf("c")]),
        ("b", vec![Val("v")]),
        ("c", vec![Val("w")]),
    ];
    let mut s = Solver::new(Vals::new(&program), Limits::new(2, None));
    let g = s.graph(&[("a", ())], &Cancel::new());
    assert_eq!(status_of(&g, "a"), Status::Incomplete(Cut::MaxContexts));
    assert_eq!((g.stats.walks, g.stats.value_walks), (2, 1));
    assert_eq!(g.stats.cuts.get(&Cut::MaxContexts), Some(&1));

    // the budget: one body read by the breadth-first loop; `b` was walked for a value and is still on the frontier
    let program = [("a", vec![RetOf("b"), Call("b")]), ("b", vec![Val("v")])];
    let mut s = solver(&program);
    let g = s.graph_within(
        &[Start::Call("a", ())],
        &Budget::new(None, Some(1)),
        &Cancel::new(),
    );
    assert_eq!(status_of(&g, "a"), Status::Finished);
    assert_eq!(status_of(&g, "b"), Status::Frontier);
    assert_eq!((g.stats.walks, g.stats.value_walks), (2, 1));
    assert_eq!(g.edges.len(), 1, "the edge to the frontier is there");
}

#[test]
fn max_contexts_per_function_counts_a_context_read_by_an_ask_and_later_by_the_loop_once() {
    let program = [("a", vec![RetOf("b"), Call("b")]), ("b", vec![Val("v")])];
    let limits = Limits {
        max_contexts_per_function: Some(1),
        ..Limits::default()
    };
    let g = Solver::new(Vals::new(&program), limits).graph(&[("a", ())], &Cancel::new());
    assert!(g.contexts.iter().all(|c| c.status == Status::Finished));
    assert!(g.stats.cuts.is_empty());
    assert_eq!(g.stats.reuse_hits, 1, "the loop found `b` in the memo");
}

#[test]
fn a_cut_callee_marks_its_asker_and_a_second_ask_does_not_walk_it() {
    let program = [
        ("a", vec![RetOf("b"), RetOf("b")]),
        ("b", vec![RetOf("c")]),
        ("c", vec![Val("v")]),
    ];
    let limits = Limits {
        max_nesting: 2,
        ..Limits::default()
    };
    let mut s = Solver::new(Vals::new(&program), limits);
    let g = s.graph(&[("a", ())], &Cancel::new());
    assert_eq!(
        s.lang().walked(),
        ["a", "b"],
        "`c` is cut, `b` is asked twice"
    );
    assert_eq!(status_of(&g, "a"), Status::Incomplete(Cut::MaxNesting));
    assert_eq!(g.stats.value_walks, 1);
    assert!(
        value_of(&mut s, "a").wide,
        "a cut callee is unknown to its asker"
    );
}

#[test]
fn max_nesting_cuts_at_depth_64() {
    let limits = Limits {
        max_nesting: 64,
        ..Limits::default()
    };
    let names: Vec<&'static str> = (0..70).map(|i| leak(format!("f{i}"))).collect();
    let mut program: Vec<(&'static str, Vec<Line>)> = names
        .windows(2)
        .map(|w| (w[0], vec![RetOf(w[1])]))
        .collect();
    program.push((names[69], vec![Val("v")]));
    let mut s = Solver::new(Vals::new(&program), limits);
    let g = s.graph(&[("f0", ())], &Cancel::new());
    assert_eq!(status_of(&g, "f0"), Status::Incomplete(Cut::MaxNesting));
    assert_eq!(
        s.lang().walked().len(),
        64,
        "f0 .. f63; f64 is past the cap"
    );
    assert_eq!(g.stats.cuts.get(&Cut::MaxNesting), Some(&1));
}

#[test]
fn a_group_that_does_not_settle_is_cut_with_the_widest_value() {
    let (mut s, g) = run(&[("a", vec![Grow("a")])], "a");
    assert_eq!(status_of(&g, "a"), Status::Incomplete(Cut::MaxRounds));
    assert_eq!(g.stats.cuts.get(&Cut::MaxRounds), Some(&1));
    assert_eq!(g.stats.walks, 33, "the first walk and 32 rounds");
    assert_eq!(s.lang().counted.get(), 1);
    assert!(value_of(&mut s, "a").wide);
}

#[test]
fn a_member_cut_only_by_the_round_cap_answers_widest_and_does_not_mark_its_askers() {
    let program = [("c", vec![RetOf("a"), Call("a")]), ("a", vec![Grow("a")])];
    let (mut s, g) = run(&program, "c");
    assert_eq!(status_of(&g, "a"), Status::Incomplete(Cut::MaxRounds));
    assert_eq!(status_of(&g, "c"), Status::Finished, "its asker is not cut");
    assert!(value_of(&mut s, "c").wide, "it was told the widest value");
}

#[test]
fn every_other_cut_answers_none_and_marks_the_asker() {
    let program = [("c", vec![RetOf("a"), Call("a")]), ("a", vec![Val("v")])];
    let mut s = Solver::new(Vals::new(&program), Limits::new(1, None));
    let g = s.graph(&[("c", ())], &Cancel::new());
    assert_eq!(status_of(&g, "c"), Status::Incomplete(Cut::MaxContexts));
    assert!(value_of(&mut s, "c").wide, "None is unknown to the toy");
}

// every small program, against a reference

/// The reference: every value starts empty, every function is walked with a handle that answers the table, until no value and no site changes.
fn reference(
    program: &[(&'static str, Vec<Line>)],
) -> BTreeMap<&'static str, (Val, Vec<SiteCalls<Vals>>)> {
    struct Table<'a>(&'a RefCell<BTreeMap<&'static str, Val>>);
    impl Ask<Vals> for Table<'_> {
        fn returns(&self, g: &'static str, _: &()) -> Option<Val> {
            Some(self.0.borrow().get(g).cloned().unwrap_or_default())
        }
    }
    let lang = Vals::new(program);
    let table = RefCell::new(program.iter().map(|(f, _)| (*f, Val::default())).collect());
    let mut sites: BTreeMap<&'static str, Vec<SiteCalls<Vals>>> = BTreeMap::new();
    loop {
        let mut changed = false;
        for (f, _) in program {
            let s = lang.walk(f, &(), &Table(&table), &Cancel::new());
            if table.borrow()[f] != s.returns {
                table.borrow_mut().insert(f, s.returns);
                changed = true;
            }
            if !same_sites::<Vals>(sites.get(f).map_or(&[], Vec::as_slice), &s.sites) {
                sites.insert(f, s.sites);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let table = table.into_inner();
    program
        .iter()
        .map(|(f, _)| (*f, (table[f].clone(), sites.remove(f).unwrap_or_default())))
        .collect()
}

/// A hand-written generator: no crate.
struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }
}

#[test]
fn every_small_program_gives_what_the_reference_gives_from_every_entry() {
    const NAMES: [&str; 4] = ["f0", "f1", "f2", "f3"];
    const VALUES: [&str; 2] = ["v0", "v1"];
    const PROGRAMS: usize = 20_000;
    let started = std::time::Instant::now();
    let mut rng = Lcg(0x5eed);
    let mut contexts_compared = 0usize;
    for case in 0..PROGRAMS {
        let n = 1 + rng.below(4);
        let program: Vec<(&'static str, Vec<Line>)> = (0..n)
            .map(|i| {
                let lines = (0..rng.below(4))
                    .map(|_| {
                        let g = NAMES[rng.below(n)];
                        match rng.below(6) {
                            0 => Call(g),
                            1 => Ret(g),
                            2 => RetOf(g),
                            3 => CallOf(g),
                            4 => Each(g),
                            _ => Val(VALUES[rng.below(2)]),
                        }
                    })
                    .collect();
                (NAMES[i], lines)
            })
            .collect();
        let expected = reference(&program);
        for (entry, _) in &program {
            let (mut s, g) = run(&program, entry);
            super::tests::no_dangling(&g);
            for (f, (value, sites)) in &expected {
                let got = s.summary(f, &(), &Cancel::new());
                assert_eq!(
                    &got.returns, value,
                    "case {case} {program:?} entry {entry}: value of {f}"
                );
                assert!(
                    same_sites::<Vals>(&got.sites, sites),
                    "case {case} {program:?} entry {entry}: sites of {f}"
                );
                assert!(got.cut.is_none());
                contexts_compared += 1;
            }
        }
    }
    eprintln!(
        "{PROGRAMS} programs, {contexts_compared} contexts compared, {:?}",
        started.elapsed()
    );
}
