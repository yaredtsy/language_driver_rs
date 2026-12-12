//! Which parameters of a def can reach a call (`docs/03-typescript/12-context-layer/07-tc3-variables-and-captures.md`, "Relevance (step 6)"; the rule of
//! `06-tc2` §8, through variables). A parameter that cannot is unknown in every key, so callers that differ only in it share a context.
//!
//! Neutral, as `needs` is: it imports nothing from `sem` and asks only `World`, so a test answers it with tables made by hand.

use rustc_hash::FxHashSet;

use crate::eval::World;
use crate::flow::{DefId, Expr, Flow, FlowKind, Part, Returns};
use crate::needs::{Reads, each_expr};

/// For each parameter of `def` (in `Flow::params` order): whether its value can reach a call of the body, and **last**, one more flag, for the def's `this`
/// (TC5 step 4): so `params.len() + 1` flags, also for a def with no parameter (then `[this]`). Empty only for a def whose table the world does not have (a
/// key is never made for one: `walk::key_of` gives the open key).
///
/// The **sinks** are every site's callee and arguments, every hand-over's value, and each variable of `def` that a nested def named in the table needs
/// (`World::needs`): that def is handed over or called with the variable's value in its captures. From the sinks a worklist marks the **atoms** an expression
/// is made of, `OneOf` members included: `Param(i)` marks parameter `i`; `Var(v)` of this def marks `v`'s row. A marked row marks the atoms of everything
/// assigned to it **only when it is capable**, and the parameter it is the row of whether it is or not (D69, step 4e-c: the type of a row that is not capable
/// is read where no value is known, and a value reaches such a row only through a cast, so a parameter whose only way to a call is a data-typed row is no
/// reason for a context; with a cast the parameter is not in the key, the row is data, and the site keeps the engine's answer: sound). A hand-over is still a
/// sink, whatever it initializes (D22): `const n: number = cb.length` hands `cb.length` over, so `cb` stays relevant. A marked parameter marks the atoms of its
/// default and its own row (the body may assign it). A
/// condition is not in the table, so a parameter read only in one is not marked; a return is not there either until TC6, which adds it to the sinks.
///
/// `this` is marked from the atom `Expr::This(d)` with `d == def`, when the layer reads `instances`, wherever `Expr::Param(i)` would mark `i`: a sink, what a
/// marked row is assigned, a default.
pub(crate) fn relevant(world: &dyn World, def: DefId) -> Box<[bool]> {
    let Some(flow) = world.flow(def) else {
        return Box::new([]);
    };
    let reads = Reads::of(world);
    let mut marks = Marks {
        flow: &flow,
        def,
        reads,
        params: vec![false; flow.params.len()],
        this: false,
        rows: vec![false; flow.vars.len()],
        work: Vec::new(),
    };
    for site in &flow.sites {
        marks.atoms(&site.callee);
        for arg in site.args.iter().flatten() {
            marks.atoms(&arg.value);
        }
    }
    for held in &flow.handed {
        marks.atoms(&held.value);
    }
    // a returned expression is a sink too (TC6 step 4): the caller gets what the return holds, so a parameter that can reach one is relevant, or a callee
    // that only returns its argument (`function ident(x) { return x; }`) would leave `x` unknown in every key
    if reads.returns
        && let Returns::Of(returned) = &flow.returns
    {
        for expr in returned.iter() {
            marks.atoms(expr);
        }
    }
    // a nested def named anywhere in the table is given what it needs: a variable of this def that it needs is read by the code it makes
    let mut named: FxHashSet<DefId> = FxHashSet::default();
    let mut nested: Vec<DefId> = Vec::new();
    each_expr(&flow, reads, &mut |expr| {
        // a field read still names the initializer (TC5 step 4c, review 3.4): the def it gives without `INSTANCES`, and what the field starts as with it
        let handle = match expr {
            Expr::Def(handle) => Some(handle),
            Expr::Field(read) => Some(&read.init),
            _ => None,
        };
        if let Some(handle) = handle
            && named.insert(*handle)
        {
            nested.push(*handle);
        }
    });
    for handle in nested {
        for var in world.needs(handle).iter().filter(|var| var.def == def) {
            if var.is_this() {
                // the nested def reads this def's `this` (TC5 step 4b): it is handed over in the captures
                marks.this = true;
            } else if let Some(row) = flow.var_index(var.at) {
                marks.row(row);
            }
        }
    }
    // `super(…)` hands the body's `this` to the base constructor (TC5 step 4b)
    if reads.instances && flow.sites.iter().any(|site| site.kind == FlowKind::Super) {
        marks.this = true;
    }
    marks.settle();
    let mut flags = marks.params;
    flags.push(marks.this);
    flags.into()
}

/// What a worklist still has to follow: a marked row (its assignments) or a marked parameter (its default).
enum Work {
    Row(usize),
    Param(usize),
}

struct Marks<'a> {
    flow: &'a Flow,
    def: DefId,
    /// What the layer reads: with `objects` an atom is looked for inside a member read, an object and a default too; with `instances`, inside the callee of a
    /// `new`.
    reads: Reads,
    params: Vec<bool>,
    /// Whether the def's own `this` can reach a call.
    this: bool,
    rows: Vec<bool>,
    work: Vec<Work>,
}

impl Marks<'_> {
    /// Marks each atom of `expr`.
    fn atoms(&mut self, expr: &Expr) {
        match expr {
            Expr::Param(i) => self.param(*i as usize),
            Expr::Var(id) if id.def == self.def => {
                if let Some(row) = self.flow.var_index(id.at) {
                    self.row(row);
                }
            }
            Expr::OneOf(members) => members.iter().for_each(|member| self.atoms(member)),
            Expr::Member(object, _) | Expr::Omit(object, _) => {
                if self.reads.objects {
                    self.atoms(object);
                }
            }
            Expr::Object(parts) => {
                if self.reads.objects {
                    for part in parts {
                        match part {
                            Part::Named(_, value) | Part::Spread(value) => self.atoms(value),
                            Part::Unnamed => {}
                        }
                    }
                }
            }
            Expr::Default(value, default) => {
                if self.reads.objects {
                    self.atoms(value);
                    self.atoms(default);
                }
            }
            Expr::Unknown
            | Expr::Data
            | Expr::Undefined
            | Expr::Def(_)
            | Expr::Anon(_)
            | Expr::Class(_)
            | Expr::Var(_)
            | Expr::Call(_) => {}
            Expr::New(callee) => {
                if self.reads.instances {
                    self.atoms(callee);
                }
            }
            // the def's own `this`; another def's is a variable a nested def captures (`VarId::this_of`)
            Expr::This(d) => {
                if self.reads.instances && *d == self.def {
                    self.this = true;
                }
            } // a field read (TC5 step 4c): `Def(init)` without `INSTANCES`; with it, the value is the object's
            Expr::Field(read) => {
                if self.reads.instances {
                    self.atoms(&read.object);
                }
            }
        }
    }

    fn param(&mut self, index: usize) {
        if index < self.params.len() && !self.params[index] {
            self.params[index] = true;
            self.work.push(Work::Param(index));
            // the body may assign the parameter: what it is assigned reaches a call through it
            if let Some(row) = self.flow.param_var(index as u32) {
                self.row(row);
            }
        }
    }

    fn row(&mut self, row: usize) {
        if !self.rows[row] {
            self.rows[row] = true;
            self.work.push(Work::Row(row));
        }
    }

    /// Follows what each marked row and parameter reads until nothing new is marked.
    fn settle(&mut self) {
        let flow = self.flow;
        while let Some(next) = self.work.pop() {
            match next {
                Work::Row(row) => {
                    let var = &flow.vars[row];
                    // D69 (step 4e-c): a row that is not capable is read where no value is known; what is assigned to it reaches a call only
                    // through a cast, and then the row is data, so nothing it is assigned is a reason for a context
                    if var.capable {
                        for value in &var.assigned {
                            self.atoms(value);
                        }
                    }
                    if let Some(index) = var.param {
                        self.param(index as usize);
                    }
                }
                Work::Param(index) => {
                    if let Some(default) = &flow.params[index].default {
                        self.atoms(default);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use typescript_syntax::Span;

    use super::*;
    use crate::caps::Caps;
    use crate::flow::{Arg, FlowKind, HandedFlow, MemberOf, Param, SiteFlow, Var, VarId};
    use crate::nested::CaptureList;
    use crate::value::{Captures, Value};

    /// A world of hand-made tables.
    struct Tables(HashMap<DefId, Arc<Flow>>, Caps);

    impl World for Tables {
        fn flow(&self, def: DefId) -> Option<Arc<Flow>> {
            self.0.get(&def).map(Arc::clone)
        }

        fn widened(&self) {}

        fn knows(&self, caps: Caps) -> bool {
            self.1.contains(caps)
        }

        fn note(&self, _key: &'static str) {}

        fn needs(&self, def: DefId) -> Arc<[VarId]> {
            Arc::from(crate::needs::needs(self, def))
        }

        fn needs_known(&self, _def: DefId) -> Option<Arc<[VarId]>> {
            None
        }

        fn relevant(&self, def: DefId) -> Arc<[bool]> {
            Arc::from(relevant(self, def))
        }

        fn trust(&self, _var: VarId) -> crate::trust::Trust {
            unreachable!("these tests do not evaluate")
        }

        fn trust_known(&self, _var: VarId) -> Option<crate::trust::Trust> {
            unreachable!("these tests do not evaluate")
        }

        fn capture(&self, _list: Vec<(VarId, Value)>) -> (Option<Captures>, u32) {
            unreachable!("these tests do not evaluate")
        }

        fn captured(&self, _captures: Captures) -> CaptureList {
            unreachable!("these tests do not evaluate")
        }

        fn object(
            &self,
            _members: Vec<(Box<str>, Value)>,
            _complete: bool,
        ) -> (Option<crate::value::ObjectId>, u32) {
            (None, 0)
        }

        fn object_data(&self, _id: crate::value::ObjectId) -> crate::nested::ObjectData {
            unreachable!("these tests do not evaluate")
        }

        fn module_value(&self, _var: VarId) -> Value {
            unreachable!("these tests do not evaluate")
        }

        fn member(&self, _class: DefId, _name: &str) -> MemberOf {
            unreachable!("these tests do not evaluate")
        }

        fn bases(&self, _class: DefId) -> Arc<[DefId]> {
            unreachable!("these tests do not evaluate")
        }

        fn field_functions(
            &self,
            _class: DefId,
            _name: &str,
        ) -> Option<Arc<crate::flow::FieldFunctions>> {
            None
        }

        fn static_class_at(
            &self,
            _def: DefId,
            _site_index: usize,
            _slot: crate::flow::Slot,
            _value: &Expr,
        ) -> Option<DefId> {
            None
        }

        fn returns(&self, _def: DefId, _key: crate::key::KeyId) -> crate::value::Value {
            crate::value::Value::unknown()
        }

        fn call_targets(
            &self,
            _env: &crate::env::Env,
            _site: usize,
        ) -> Option<Arc<[crate::eval::CallTarget]>> {
            Some(Arc::from([crate::eval::CallTarget::Unknown]))
        }
    }

    fn d(index: u32) -> DefId {
        DefId::new(0, 0, Some(index))
    }

    fn param(default: Option<Expr>) -> Param {
        Param {
            rest: false,
            named: true,
            default,
            assigned: false,
            capable: true,
            uses: Default::default(),
        }
    }

    /// The row of the variable at `at`: the parameter `param` when it is one, with these assignments.
    fn row(at: u32, param: Option<u32>, assigned: Vec<Expr>) -> Var {
        Var {
            at,
            param,
            capable: true,
            assigned: assigned.into(),
            open: false,
            uses: Default::default(),
        }
    }

    fn var(def: DefId, at: u32) -> Expr {
        Expr::Var(VarId { def, at })
    }

    fn site(callee: Expr, args: Vec<Expr>) -> SiteFlow {
        SiteFlow {
            span: Span { start: 0, end: 0 },
            kind: FlowKind::Call,
            callee,
            receiver: None,
            args: Some(
                args.into_iter()
                    .map(|value| Arg {
                        value,
                        spread: false,
                    })
                    .collect(),
            ),
            anon: None,
        }
    }

    /// A table with these parameters, rows and sites, nested in `around`.
    fn table(
        around: Option<DefId>,
        params: Vec<Param>,
        vars: Vec<Var>,
        sites: Vec<SiteFlow>,
        handed: Vec<Expr>,
    ) -> Arc<Flow> {
        Arc::new(Flow {
            params: params.into(),
            sites: sites.into(),
            anons: Box::new([]),
            handed: handed
                .into_iter()
                .map(|value| HandedFlow {
                    at: None,
                    value,
                    written: false,
                })
                .collect(),
            unhandled: 0,
            vars: vars.into(),
            unmodelled: 0,
            around,
            this_uses: None,
            arrow: false,
            returns: crate::flow::Returns::Unknown,
        })
    }

    /// A world whose layer is `Caps::BUILT`.
    fn world(tables: Vec<(DefId, Arc<Flow>)>) -> Tables {
        Tables(tables.into_iter().collect(), Caps::BUILT)
    }

    /// One def, `d(0)`, at the top of its file, and what `relevant` says of it: the flags of its parameters and, last, the one of `this`.
    fn with_this(
        params: Vec<Param>,
        vars: Vec<Var>,
        sites: Vec<SiteFlow>,
        handed: Vec<Expr>,
    ) -> Vec<bool> {
        let world = world(vec![(d(0), table(None, params, vars, sites, handed))]);
        relevant(&world, d(0)).to_vec()
    }

    /// `with_this` without the last flag: what the tests of the parameters say.
    fn of(
        params: Vec<Param>,
        vars: Vec<Var>,
        sites: Vec<SiteFlow>,
        handed: Vec<Expr>,
    ) -> Vec<bool> {
        let mut flags = with_this(params, vars, sites, handed);
        flags.pop();
        flags
    }

    #[test]
    fn this_is_the_last_flag_and_is_marked_by_the_defs_own_this_with_instances() {
        // `function f(a) { this.m(a) }`: the callee reads `this` of `d(0)`: parameters, then `this`
        let reads_this = || {
            with_this(
                vec![param(None)],
                vec![],
                vec![site(
                    Expr::Member(Box::new(Expr::This(d(0))), "m".into()),
                    vec![],
                )],
                vec![],
            )
        };
        assert_eq!(reads_this(), [false, true]);
        // a def with no parameter has the one flag
        assert_eq!(
            with_this(
                vec![],
                vec![],
                vec![site(
                    Expr::Member(Box::new(Expr::This(d(0))), "m".into()),
                    vec![]
                )],
                vec![]
            ),
            [true]
        );
        // another def's `this` marks nothing here (4b), and a body that never names `this` says `false`
        assert_eq!(
            with_this(vec![], vec![], vec![site(Expr::This(d(9)), vec![])], vec![]),
            [false]
        );
        // without `INSTANCES` the atom is not read
        let mut off = world(vec![(
            d(0),
            table(
                None,
                vec![],
                vec![],
                vec![site(Expr::This(d(0)), vec![])],
                vec![],
            ),
        )]);
        off.1 = Caps::BUILT - Caps::INSTANCES;
        assert_eq!(*relevant(&off, d(0)), [false]);
    }

    #[test]
    fn a_parameter_the_body_does_not_use_is_not_relevant() {
        assert_eq!(of(vec![param(None)], vec![], vec![], vec![]), [false]);
        // a call that does not use it
        assert_eq!(
            of(
                vec![param(None)],
                vec![],
                vec![site(Expr::Def(d(5)), vec![Expr::Data])],
                vec![]
            ),
            [false]
        );
    }

    #[test]
    fn a_callee_an_argument_and_a_hand_over_are_sinks() {
        let two = || vec![param(None), param(None)];
        assert_eq!(
            of(two(), vec![], vec![site(Expr::Param(0), vec![])], vec![]),
            [true, false]
        );
        assert_eq!(
            of(
                two(),
                vec![],
                vec![site(Expr::Def(d(5)), vec![Expr::Data, Expr::Param(1)])],
                vec![]
            ),
            [false, true]
        );
        assert_eq!(
            of(two(), vec![], vec![], vec![Expr::Param(1)]),
            [false, true]
        );
        // a member of a join is an atom
        assert_eq!(
            of(
                two(),
                vec![],
                vec![site(
                    Expr::OneOf([Expr::Def(d(5)), Expr::Param(0)].into()),
                    vec![]
                )],
                vec![]
            ),
            [true, false]
        );
    }

    #[test]
    fn a_parameter_read_through_a_member_reaches_the_call_only_with_objects() {
        // `cb.k()`, `({ k: cb }).k()`, `const { k = cb } = o; k()`'s shapes: the callee is a member of the parameter, an object holding it, a default of it
        let p = || Box::new(Expr::Param(0));
        let callees = [
            Expr::Member(p(), "k".into()),
            Expr::Member(
                Box::new(Expr::Object(
                    [Part::Named("k".into(), Expr::Param(0))].into(),
                )),
                "k".into(),
            ),
            Expr::Default(Box::new(Expr::Unknown), p()),
            Expr::Omit(p(), ["j".into()].into()),
        ];
        for callee in callees {
            let tables = || {
                vec![(
                    d(0),
                    table(
                        None,
                        vec![param(None)],
                        vec![],
                        vec![site(callee.clone(), vec![])],
                        vec![],
                    ),
                )]
            };
            let mut on = world(tables());
            assert_eq!(*relevant(&on, d(0)), [true, false], "{callee:?}");
            on.1 = Caps::BUILT - Caps::OBJECTS - Caps::INSTANCES;
            assert_eq!(*relevant(&on, d(0)), [false, false], "{callee:?} off");
        }
    }

    #[test]
    fn a_parameter_read_only_by_a_new_is_relevant_with_instances_and_not_without() {
        // `f(new p)`: the only reading of the parameter is the callee of a `new` in a site's argument
        let tables = || {
            vec![(
                d(0),
                table(
                    None,
                    vec![param(None)],
                    vec![],
                    vec![site(
                        Expr::Def(d(5)),
                        vec![Expr::New(Box::new(Expr::Param(0)))],
                    )],
                    vec![],
                ),
            )]
        };
        let mut on = world(tables());
        assert_eq!(*relevant(&on, d(0)), [true, false]);
        on.1 = Caps::BUILT - Caps::INSTANCES;
        assert_eq!(*relevant(&on, d(0)), [false, false]);
    }

    #[test]
    fn a_parameter_reaches_a_call_through_a_local_and_through_a_chain_of_locals() {
        // `const h = cb; h();`
        assert_eq!(
            of(
                vec![param(None)],
                vec![row(10, None, vec![Expr::Param(0)])],
                vec![site(var(d(0), 10), vec![])],
                vec![]
            ),
            [true]
        );
        // `const a = p; const b = a; b();` and `q` is never read
        assert_eq!(
            of(
                vec![param(None), param(None)],
                vec![
                    row(10, None, vec![Expr::Param(0)]),
                    row(20, None, vec![var(d(0), 10)])
                ],
                vec![site(var(d(0), 20), vec![])],
                vec![]
            ),
            [true, false]
        );
        // a local nothing reads does not mark what it holds
        assert_eq!(
            of(
                vec![param(None)],
                vec![row(10, None, vec![Expr::Param(0)])],
                vec![],
                vec![]
            ),
            [false]
        );
    }

    #[test]
    fn a_parameter_assigned_from_another_makes_the_other_relevant() {
        // `function f(x, y) { x = y; x(); }`: the read of `x` is its row, which holds `y`
        assert_eq!(
            of(
                vec![param(None), param(None)],
                vec![
                    row(1, Some(0), vec![Expr::Param(0), Expr::Param(1)]),
                    row(2, Some(1), vec![Expr::Param(1)])
                ],
                vec![site(var(d(0), 1), vec![])],
                vec![]
            ),
            [true, true]
        );
    }

    #[test]
    fn a_default_is_followed_from_a_relevant_parameter_only() {
        // `function f(a, b = a) { b(); }`
        let params = || vec![param(None), param(Some(Expr::Param(0)))];
        assert_eq!(
            of(params(), vec![], vec![site(Expr::Param(1), vec![])], vec![]),
            [true, true]
        );
        // `b` is never used, so its default does not make `a` relevant
        assert_eq!(of(params(), vec![], vec![], vec![]), [false, false]);
    }

    #[test]
    fn a_variable_a_nested_def_needs_is_a_sink_when_the_def_is_named() {
        // `function wrap(cb) { function inner() { cb(); } later(inner); }`: `inner` = d(1) reads wrap's row of `cb`
        let (wrap, inner) = (d(0), d(1));
        let tables = |named: bool| {
            world(vec![
                (
                    wrap,
                    table(
                        None,
                        vec![param(None), param(None)],
                        vec![row(1, Some(0), vec![]), row(2, Some(1), vec![])],
                        vec![site(
                            Expr::Def(d(7)),
                            if named {
                                vec![Expr::Def(inner)]
                            } else {
                                vec![]
                            },
                        )],
                        vec![],
                    ),
                ),
                (
                    inner,
                    table(
                        Some(wrap),
                        vec![],
                        vec![],
                        vec![site(var(wrap, 1), vec![])],
                        vec![],
                    ),
                ),
            ])
        };
        // the nested def is handed over: `cb` is captured, `other` is not
        assert_eq!(relevant(&tables(true), wrap).to_vec(), [true, false, false]);
        // not named anywhere: nothing needs it
        assert_eq!(
            relevant(&tables(false), wrap).to_vec(),
            [false, false, false]
        );
    }

    #[test]
    fn a_variable_of_another_def_is_not_this_defs_row_and_a_def_without_a_table_has_no_flags() {
        let world = world(vec![(
            d(0),
            table(
                None,
                vec![param(None)],
                vec![],
                // a variable of another def with the same place as nothing here: not a row of this table
                vec![site(var(d(9), 1), vec![])],
                vec![],
            ),
        )]);
        assert_eq!(relevant(&world, d(0)).to_vec(), [false, false]);
        assert!(relevant(&world, d(3)).is_empty());
    }
}
