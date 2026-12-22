//! What a walk may ask (`Ask::returns`) and the rules behind the answer: docs/02-tree-rules/09-return-values.md §5 and §6.
//!
//! The solver keeps a **stack** of the walks in progress. The walk the breadth-first loop started is at depth 0; every walk made to answer a
//! question is one above its asker. Each frame remembers the lowest depth its walk (or anything it asked) read while that depth was still
//! running. A walk that read none is final and goes into the memo; one that read a lower running depth waits (is *parked*) under the frame it
//! read; one whose lowest depth is its own is the *head* of a group, and walks the group again, member by member, until nothing changes.
//! A walk here is simply run again: a language's walk reads data, so running it again is the whole replay.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use super::{Ask, Cancel, Lang, Limits, Memo, Node, SolveReport, Summary, Target};
use crate::graph::Cut;

/// Rounds a group may take before its members are given the language's widest value.
const MAX_ROUNDS: u32 = 32;
/// Whether `SOLVE_PROBE` is set: a measure, not an answer.
fn probing() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("SOLVE_PROBE").is_some())
}
/// "No running depth read": larger than any depth.
const NONE: usize = usize::MAX;

/// One walk in progress.
struct Frame {
    /// Its slot.
    ix: usize,
    /// The lowest running depth this walk (or anything it asked) read.
    lowest: usize,
    /// A cut this walk read (a callee that was cut): its summary gets it.
    cut: Option<Cut>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    /// Its walk is on the stack, at this depth.
    Running(usize),
    /// Walked, waiting for the fixpoint of its group.
    Member,
    /// Final: in the memo.
    Done,
}

struct Slot<L: Lang> {
    state: State,
    /// The group this context belongs to, as a chain to follow to its head (path shortening in `find`). `None`: a head, or alone.
    head: Option<usize>,
    /// The latest summary while the context is a member: its value so far.
    current: Option<Summary<L>>,
    /// A cut this context's walk read, kept while it waits for its group.
    cut: Option<Cut>,
}

/// What a test can see of the order things happened in.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Walk,
    Memo,
}

struct St<L: Lang> {
    ids: HashMap<Node<L>, usize>,
    nodes: Vec<Node<L>>,
    slots: Vec<Slot<L>>,
    stack: Vec<Frame>,
    /// Members waiting for a group, in the order their walks ended.
    parked: Vec<usize>,
    /// Contexts cut in this call, with why, and whether the memo holds this call's (cut) summary of it. Kept for the rest of the call.
    cut_here: HashMap<Node<L>, (Cut, bool)>,
    /// Contexts read in this call, and how many of each function: `Limits::max_contexts_per_function`. Only counted into, never iterated.
    read: HashSet<Node<L>>,
    per_function: HashMap<L::Func, u32>,
    walks: u64,
    value_walks: u64,
    /// What the groups and the stack did, for [`SolveReport`].
    report: SolveReport,
    #[cfg(test)]
    trace: Vec<Event>,
}

impl<L: Lang> St<L> {
    fn event(&mut self, _what: EventKind) {
        #[cfg(test)]
        self.trace.push(match _what {
            EventKind::Walk => Event::Walk,
            EventKind::Memo => Event::Memo,
        });
    }

    /// The head of `i`'s group, shortening the chain on the way.
    fn find(&mut self, i: usize) -> usize {
        let mut root = i;
        while let Some(up) = self.slots[root].head {
            root = up;
        }
        let mut at = i;
        while at != root {
            let up = self.slots[at].head.expect("not a root, so it has a head");
            self.slots[at].head = Some(root);
            at = up;
        }
        root
    }

    /// `i`'s whole group goes under `head`'s.
    fn union_into(&mut self, i: usize, head: usize) {
        let (a, b) = (self.find(i), self.find(head));
        if a != b {
            self.slots[a].head = Some(b);
        }
    }

    /// The walk on top of the stack (the asker) read a running context at depth `d`.
    fn read_depth(&mut self, d: usize) {
        if let Some(top) = self.stack.last_mut() {
            top.lowest = top.lowest.min(d);
        }
    }

    /// The asker read a callee that was cut.
    fn read_cut(&mut self, why: Cut) {
        if let Some(top) = self.stack.last_mut() {
            top.cut.get_or_insert(why);
        }
    }

    /// Every member parked under `head`, taken out of the waiting list.
    fn take_parked(&mut self, head: usize) -> Vec<usize> {
        let all = std::mem::take(&mut self.parked);
        let (mine, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|&c| self.find(c) == head);
        self.parked = rest;
        mine
    }

    fn function_full(&self, node: &Node<L>, limit: Option<u32>) -> bool {
        limit.is_some_and(|m| {
            !self.read.contains(node) && self.per_function.get(&node.0).is_some_and(|n| *n >= m)
        })
    }

    fn note_read(&mut self, node: &Node<L>) {
        if self.read.insert(node.clone()) {
            *self.per_function.entry(node.0).or_insert(0) += 1;
        }
    }
}

enum EventKind {
    Walk,
    Memo,
}

/// The handle a language's walk gets, and the rules behind it. One per `graph_within` or `summary` call.
pub(super) struct Engine<'a, L: Lang> {
    lang: &'a L,
    /// Borrowed for a lookup or an insert and never across a walk: the walk of a callee inserts into it too.
    memo: &'a RefCell<Memo<L>>,
    limits: &'a Limits,
    cancel: &'a Cancel,
    st: RefCell<St<L>>,
}

impl<'a, L: Lang> Engine<'a, L> {
    pub(super) fn new(
        lang: &'a L,
        memo: &'a RefCell<Memo<L>>,
        limits: &'a Limits,
        cancel: &'a Cancel,
    ) -> Self {
        Engine {
            lang,
            memo,
            limits,
            cancel,
            st: RefCell::new(St {
                ids: HashMap::new(),
                nodes: Vec::new(),
                slots: Vec::new(),
                stack: Vec::new(),
                parked: Vec::new(),
                cut_here: HashMap::new(),
                read: HashSet::new(),
                per_function: HashMap::new(),
                walks: 0,
                value_walks: 0,
                report: SolveReport::default(),
                #[cfg(test)]
                trace: Vec::new(),
            }),
        }
    }

    /// Bodies walked so far in this call: the breadth-first loop's, the questions', and every round's.
    pub(super) fn walks(&self) -> u64 {
        self.st.borrow().walks
    }

    pub(super) fn value_walks(&self) -> u64 {
        self.st.borrow().value_walks
    }

    /// What the stack and the groups did in this call.
    pub(super) fn report(&self) -> SolveReport {
        self.st.borrow().report.clone()
    }

    #[cfg(test)]
    pub(super) fn trace(&self) -> Vec<Event> {
        self.st.borrow().trace.clone()
    }

    /// The breadth-first loop is about to read `node`: has this call read `node`'s function more times than a limit allows?
    pub(super) fn function_full(&self, node: &Node<L>) -> bool {
        self.st
            .borrow()
            .function_full(node, self.limits.max_contexts_per_function)
    }

    /// The breadth-first loop reads `node`. A context read before (by a question) is not counted again.
    pub(super) fn note_read(&self, node: &Node<L>) {
        self.st.borrow_mut().note_read(node);
    }

    /// `node`'s summary is in the memo and this call can use it: complete, or cut by this call (a cut summary of an earlier call is walked again).
    fn memo_hit(&self, node: &Node<L>) -> bool {
        let here = self
            .st
            .borrow()
            .cut_here
            .get(node)
            .is_some_and(|(_, walked)| *walked);
        here || self
            .memo
            .borrow()
            .get(node)
            .is_some_and(|s| s.cut.is_none())
    }

    /// The breadth-first loop's step: make sure `node` has a summary, walking it at depth 0 when it has none. `true` when it already had one.
    pub(super) fn root(&self, node: &Node<L>) -> bool {
        if self.memo_hit(node) {
            return true;
        }
        {
            let mut st = self.st.borrow_mut();
            debug_assert!(
                st.stack.is_empty() && st.parked.is_empty(),
                "the breadth-first loop takes the next context with a walk still in progress"
            );
            debug_assert!(
                st.slots.iter().all(|s| s.state == State::Done),
                "a context is still running or waiting between two breadth-first steps"
            );
            // everything is settled at depth 0: the tables of the last step are of no use
            st.ids.clear();
            st.nodes.clear();
            st.slots.clear();
        }
        self.walk_new(node, false);
        false
    }

    /// Walk `node`, which has no slot yet, on top of the stack.
    fn walk_new(&self, node: &Node<L>, value: bool) -> Option<L::Ret> {
        let (ix, depth) = {
            let mut st = self.st.borrow_mut();
            let depth = st.stack.len();
            let ix = st.slots.len();
            st.ids.insert(node.clone(), ix);
            st.nodes.push(node.clone());
            st.slots.push(Slot {
                state: State::Running(depth),
                head: None,
                current: None,
                cut: None,
            });
            st.stack.push(Frame {
                ix,
                lowest: NONE,
                cut: None,
            });
            st.walks += 1;
            st.value_walks += u64::from(value);
            st.report.deepest_stack = st.report.deepest_stack.max(depth as u32 + 1);
            st.event(EventKind::Walk);
            (ix, depth)
        };
        // No borrow of `st` is held here: the walk asks, and the answer borrows it again.
        let summary = self.lang.walk(node.0, &node.1, self, self.cancel);
        self.end_walk(ix, depth, summary)
    }

    /// A walk ended. What happens to it depends on the lowest running depth it read (rules 2, 3 and 4).
    fn end_walk(&self, ix: usize, depth: usize, mut summary: Summary<L>) -> Option<L::Ret> {
        let (lowest, read_cut) = {
            let st = self.st.borrow();
            let top = st.stack.last().expect("the walk's own frame");
            debug_assert_eq!(top.ix, ix);
            (top.lowest, top.cut)
        };
        // the first cut wins: a callee read earlier than the walk's own end
        let cut = read_cut.or(summary.cut);
        if lowest == NONE {
            // rule 2: it read only finished contexts
            self.st.borrow_mut().stack.pop();
            summary.cut = cut;
            let ret = self.answer_of(&summary);
            self.finalize(ix, summary);
            return ret;
        }
        if lowest < depth {
            // rule 3: it read a context running below it, so it is in that context's cycle: wait under it
            let mut st = self.st.borrow_mut();
            st.stack.pop();
            let under = st.stack[lowest].ix;
            st.union_into(ix, under);
            st.slots[ix].state = State::Member;
            st.slots[ix].cut = cut;
            let ret = summary.returns.clone();
            st.slots[ix].current = Some(summary);
            st.parked.push(ix);
            st.read_depth(lowest);
            return match cut {
                Some(why) => {
                    st.read_cut(why);
                    None
                }
                None => Some(ret),
            };
        }
        debug_assert_eq!(lowest, depth);
        summary.cut = cut;
        self.group(ix, depth, summary)
    }

    /// What an asker is told about a summary that is final: its value, or `None` (and the asker is cut) when it was cut. A group cut only by its round
    /// cap still has its value: the language's widest.
    fn answer_of(&self, summary: &Summary<L>) -> Option<L::Ret> {
        let mut st = self.st.borrow_mut();
        if st.stack.is_empty() {
            return None;
        }
        match summary.cut {
            None | Some(Cut::MaxRounds) => Some(summary.returns.clone()),
            Some(why) => {
                st.read_cut(why);
                None
            }
        }
    }

    /// `summary` is final: keep a cut for the rest of the call, put it in the memo. It is not counted here: the context may have been walked only for its value,
    /// and `graph_within` counts what it draws.
    fn finalize(&self, ix: usize, summary: Summary<L>) {
        let mut st = self.st.borrow_mut();
        debug_assert!(
            !st.parked.contains(&ix),
            "a member of a group that is not settled is in the memo"
        );
        let node = st.nodes[ix].clone();
        st.slots[ix].state = State::Done;
        st.slots[ix].current = None;
        match summary.cut {
            Some(why) => {
                st.cut_here.insert(node.clone(), (why, true));
            }
            None => {
                st.cut_here.remove(&node);
            }
        }
        st.event(EventKind::Memo);
        drop(st);
        self.memo.borrow_mut().insert(node, summary);
    }

    /// Rule 4: `head` read its own depth, so it heads a group (itself, and whatever waits under it). The group is walked again, every member in the order
    /// it was met, until no value and no site changes and nobody joined. The head's frame stays on the stack: it is the asker of every round's walk.
    fn group(&self, head: usize, depth: usize, summary: Summary<L>) -> Option<L::Ret> {
        let mut members = {
            let mut st = self.st.borrow_mut();
            st.slots[head].cut = summary.cut;
            st.slots[head].current = Some(summary);
            let mut members = st.take_parked(head);
            members.push(head);
            members.sort_unstable();
            members
        };
        // a cut a round read; the cuts of the first walks are in the members' slots
        let mut group_cut: Option<Cut> = None;
        let mut round = 0;
        let mut capped = false;
        // `SOLVE_PROBE=1`: what each round changed, kept and printed only for a group that reached the round cap
        let probe = probing();
        let mut changes: Vec<String> = Vec::new();
        'rounds: loop {
            round += 1;
            let mut changed = false;
            for &m in &members.clone() {
                if let Some(why) = self.round_limit() {
                    group_cut.get_or_insert(why);
                    break 'rounds;
                }
                let node = {
                    let mut st = self.st.borrow_mut();
                    let top = st.stack.last_mut().expect("the head's frame");
                    top.lowest = NONE;
                    top.cut = None;
                    st.walks += 1;
                    st.value_walks += 1;
                    st.event(EventKind::Walk);
                    st.nodes[m].clone()
                };
                let mut next = self.lang.walk(node.0, &node.1, self, self.cancel);
                let mut st = self.st.borrow_mut();
                if let Some(last) = st.slots[m].current.as_ref() {
                    next.returns = self.lang.grow(&last.returns, next.returns);
                }
                let top = st.stack.last().expect("the head's frame");
                let (lowest, read_cut) = (top.lowest, top.cut);
                if let Some(why) = read_cut.or(next.cut) {
                    group_cut.get_or_insert(why);
                }
                if lowest < depth {
                    // rule 4b: it read a context running below the head, so the group is part of a larger cycle
                    st.report.note_group(members.len(), round, false);
                    drop(st);
                    return self.merge(&members, head, lowest, group_cut);
                }
                if probe && let Some(before) = st.slots[m].current.as_ref() {
                    let name = self.lang.probe_show(node.0, &node.1, None);
                    if before.returns != next.returns {
                        changes.push(format!(
                            "round {round}: {name}: returns {} -> {}",
                            self.lang.probe_show(node.0, &node.1, Some(&before.returns)),
                            self.lang.probe_show(node.0, &node.1, Some(&next.returns)),
                        ));
                    }
                    if before.sites.len() != next.sites.len() {
                        changes.push(format!(
                            "round {round}: {name}: {} sites -> {}",
                            before.sites.len(),
                            next.sites.len()
                        ));
                    } else {
                        for (a, b) in before.sites.iter().zip(next.sites.iter()) {
                            if !same_sites::<L>(std::slice::from_ref(a), std::slice::from_ref(b)) {
                                changes.push(format!(
                                    "round {round}: {name}: site {:?} targets {} -> {}",
                                    a.site,
                                    a.targets.len(),
                                    b.targets.len()
                                ));
                            }
                        }
                    }
                }
                let slot = &mut st.slots[m];
                changed |= slot.current.as_ref().is_none_or(|c| {
                    c.returns != next.returns || !same_sites::<L>(&c.sites, &next.sites)
                });
                slot.current = Some(next);
            }
            // rule 4a: contexts met during the round that read a member wait under the head and are members from the next round on
            let mut joined = self.st.borrow_mut().take_parked(head);
            changed |= !joined.is_empty();
            members.append(&mut joined);
            members.sort_unstable();
            if group_cut.is_some() || !changed {
                break;
            }
            if round >= MAX_ROUNDS {
                // rule 5: it did not settle
                capped = true;
                break;
            }
        }
        // a context that joined during a pass the cut ended is a member too
        members.append(&mut self.st.borrow_mut().take_parked(head));
        members.sort_unstable();
        self.st
            .borrow_mut()
            .report
            .note_group(members.len(), round, capped);
        if probe && (capped || members.len() >= 100) {
            self.print_group(&members, head, capped, &changes);
        }
        self.settle(&members, head, group_cut, capped)
    }

    /// `SOLVE_PROBE=1`: a group that hit the round cap (with every round's changes), or a large one (its head, and how many members end holding something
    /// callable). To stderr.
    fn print_group(&self, members: &[usize], head: usize, capped: bool, changes: &[String]) {
        let st = self.st.borrow();
        let show = |m: usize, with_ret: bool| {
            let node = &st.nodes[m];
            let ret = st.slots[m].current.as_ref().map(|s| &s.returns);
            self.lang
                .probe_show(node.0, &node.1, if with_ret { ret } else { None })
        };
        let callable = members
            .iter()
            .filter(|&&m| {
                st.slots[m]
                    .current
                    .as_ref()
                    .is_some_and(|s| self.lang.probe_callable(&s.returns))
            })
            .count();
        eprintln!(
            "GROUP {} head={} members={} callable={callable}",
            if capped { "CAPPED" } else { "big" },
            show(head, false),
            members.len()
        );
        if capped {
            for &m in members {
                eprintln!("  member {}", show(m, true));
            }
            for line in changes {
                eprintln!("  {line}");
            }
        }
    }

    /// The group is final: every member's last summary goes into the memo, together.
    fn settle(
        &self,
        members: &[usize],
        head: usize,
        group_cut: Option<Cut>,
        capped: bool,
    ) -> Option<L::Ret> {
        let mut summaries = Vec::with_capacity(members.len());
        let cut = {
            let mut st = self.st.borrow_mut();
            // if any member read a cut, every member is cut
            let mut cut = group_cut.or_else(|| {
                members.iter().find_map(|&m| {
                    st.slots[m]
                        .cut
                        .or_else(|| st.slots[m].current.as_ref()?.cut)
                })
            });
            if capped {
                cut.get_or_insert(Cut::MaxRounds);
            }
            for &m in members {
                let mut s = st.slots[m]
                    .current
                    .take()
                    .expect("a member has its latest summary");
                s.cut = cut;
                if capped {
                    s.returns = self.lang.widest();
                }
                summaries.push(s);
            }
            st.stack.pop();
            cut
        };
        let mut head_summary = None;
        for (&m, s) in members.iter().zip(summaries) {
            if m == head {
                head_summary = Some((s.returns.clone(), cut));
            }
            self.finalize(m, s);
        }
        let (ret, cut) = head_summary.expect("the head is a member");
        let mut st = self.st.borrow_mut();
        if st.stack.is_empty() {
            return None;
        }
        match cut {
            None | Some(Cut::MaxRounds) => Some(ret),
            Some(why) => {
                st.read_cut(why);
                None
            }
        }
    }

    /// Rule 4b: a round read a context still running below the head. The rounds stop, every member waits under that context, and its group walks
    /// them in its own rounds.
    fn merge(
        &self,
        members: &[usize],
        head: usize,
        lowest: usize,
        group_cut: Option<Cut>,
    ) -> Option<L::Ret> {
        let mut st = self.st.borrow_mut();
        st.stack.pop();
        let under = st.stack[lowest].ix;
        for &m in members {
            st.union_into(m, under);
            st.slots[m].state = State::Member;
            if let Some(why) = group_cut {
                st.slots[m].cut.get_or_insert(why);
            }
            st.parked.push(m);
        }
        st.read_depth(lowest);
        let ret = st.slots[head]
            .current
            .as_ref()
            .expect("the head has its latest summary")
            .returns
            .clone();
        match group_cut {
            Some(why) => {
                st.read_cut(why);
                None
            }
            None => Some(ret),
        }
    }

    /// The limits before a round's walk (the head passed `max_nesting` when it started, and its context is already counted per function).
    fn round_limit(&self) -> Option<Cut> {
        if self.st.borrow().walks >= u64::from(self.limits.max_contexts) {
            Some(Cut::MaxContexts)
        } else {
            self.cancel.reason()
        }
    }
}

impl<L: Lang> Ask<L> for Engine<'_, L> {
    /// Rules 1, 3 and the memo; a context nobody has walked is walked here, on top of the asker.
    fn returns(&self, g: L::Func, key: &L::Key) -> Option<L::Ret> {
        let node: Node<L> = (g, key.clone());
        // a context cut in this call stays cut for the rest of it
        let kept = self.st.borrow().cut_here.get(&node).copied();
        if let Some((why, walked)) = kept {
            if why == Cut::MaxRounds && walked {
                let memo = self.memo.borrow();
                return memo.get(&node).map(|s| s.returns.clone());
            }
            self.st.borrow_mut().read_cut(why);
            return None;
        }
        // already final
        let known = self
            .memo
            .borrow()
            .get(&node)
            .filter(|s| s.cut.is_none())
            .map(|s| s.returns.clone());
        let mut st = self.st.borrow_mut();
        if let Some(ret) = known {
            if st.function_full(&node, self.limits.max_contexts_per_function) {
                return self.cut_here(&mut st, node, Cut::MaxContextsPerFunction);
            }
            st.note_read(&node);
            return Some(ret);
        }
        // in progress
        if let Some(&ix) = st.ids.get(&node) {
            match st.slots[ix].state {
                State::Running(d) => {
                    // rule 1: asked while it is walked: its value so far, which starts as "nothing yet"
                    st.read_depth(d);
                    let so_far = st.slots[ix].current.as_ref().map(|s| s.returns.clone());
                    drop(st);
                    return Some(so_far.unwrap_or_else(|| self.lang.pending()));
                }
                State::Member => {
                    // rule 3: it waits for its group, and the asker now depends on that group's head
                    let head = st.find(ix);
                    let State::Running(d) = st.slots[head].state else {
                        unreachable!("the head of a group in progress is running")
                    };
                    st.read_depth(d);
                    return st.slots[ix].current.as_ref().map(|s| s.returns.clone());
                }
                State::Done => {}
            }
        }
        // a context to walk: the limits first, as before a walk of the breadth-first loop
        let depth = st.stack.len();
        let why = if st.walks >= u64::from(self.limits.max_contexts) {
            Some(Cut::MaxContexts)
        } else if st.function_full(&node, self.limits.max_contexts_per_function) {
            Some(Cut::MaxContextsPerFunction)
        } else if depth >= self.limits.max_nesting as usize {
            Some(Cut::MaxNesting)
        } else {
            self.cancel.reason()
        };
        if let Some(why) = why {
            return self.cut_here(&mut st, node, why);
        }
        st.note_read(&node);
        drop(st);
        self.walk_new(&node, true)
    }
}

impl<L: Lang> Engine<'_, L> {
    /// A context asked for was cut: keep that for the rest of the call and mark the asker.
    fn cut_here(&self, st: &mut St<L>, node: Node<L>, why: Cut) -> Option<L::Ret> {
        st.report.max_nesting_cuts += u64::from(why == Cut::MaxNesting);
        st.cut_here.insert(node, (why, false));
        st.read_cut(why);
        None
    }
}

/// The sites of two summaries are the same: the same places with the same targets, in the same order.
pub(super) fn same_sites<L: Lang>(a: &[super::SiteCalls<L>], b: &[super::SiteCalls<L>]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.site == y.site
                && x.passed == y.passed
                && x.targets.len() == y.targets.len()
                && x.targets
                    .iter()
                    .zip(&y.targets)
                    .all(|(s, t)| same_target::<L>(s, t))
        })
}

fn same_target<L: Lang>(a: &Target<L>, b: &Target<L>) -> bool {
    match (a, b) {
        (Target::Call(f, k), Target::Call(g, l)) => f == g && k == l,
        (
            Target::Construct { class, init },
            Target::Construct {
                class: other,
                init: other_init,
            },
        ) => class == other && init == other_init,
        (Target::External(x), Target::External(y)) => x == y,
        (Target::Unresolved(x), Target::Unresolved(y)) => x == y,
        _ => false,
    }
}
