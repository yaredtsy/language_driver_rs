//! The body of a def as plain data (`docs/03-typescript/12-context-layer/03-design.md` §4): what `sem` understood of it, read once per program and kept.
//! It holds numbers and owned values, never an engine pointer and never a `Func<'p>`, so it can be kept inside the `Sem` and handed out as an `Arc`.

use typescript_syntax::Span;

/// A def as a number: the program's number, the file's number in it, and the outline index + 1 (0 is the file's own code). Good while that program is
/// loaded; `Sem::func` gives `None` for a number of another program. The derived order (program, file, def) is the order of a set of them (`value::Value`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct DefId {
    program: u32,
    file: u32,
    def: u32,
}

impl DefId {
    pub(crate) fn new(program: u32, file: u32, index: Option<u32>) -> DefId {
        DefId {
            program,
            file,
            def: index.map_or(0, |index| index + 1),
        }
    }

    pub(crate) fn program(self) -> u32 {
        self.program
    }

    pub(crate) fn file(self) -> u32 {
        self.file
    }

    /// The outline index; `None` for the file's own code.
    pub(crate) fn index(self) -> Option<u32> {
        self.def.checked_sub(1)
    }
}

/// What `sem` read of one def's body.
#[derive(Debug)]
pub(crate) struct Flow {
    /// The parameters of the def's own declaration, in order, without a `this` parameter. Empty for the file's code, a class, and any def that is not function-like.
    pub(crate) params: Box<[Param]>,
    /// Index for index with `Sem::call_sites`.
    pub(crate) sites: Box<[SiteFlow]>,
    /// The anonymous functions written in the body, in source order (`Expr::Anon` and `SiteFlow::anon` are places in it).
    pub(crate) anons: Box<[AnonFlow]>,
    /// The hand-overs, sorted by `at` (start, then end), ties in the order made: every def `Sem::handed_over` finds, then the names of a hand-over position it
    /// found no def for, through `expr_of`.
    pub(crate) handed: Box<[HandedFlow]>,
    /// How many nodes reading the table met of a kind a view's `expect` did not handle (`view::counted`), kept with it as `Body` keeps its own.
    pub(crate) unhandled: u64,
    /// The variables the def declares, one row each, sorted by `at` (`07-tc3` §2). `eval::solve` gives each its value.
    pub(crate) vars: Box<[Var]>,
    /// Writes of a capable variable that none of `07-tc3` §2's rows covers (each also made its variable `open`).
    pub(crate) unmodelled: u64,
    /// The def this one is nested in; `None` at the top of its file (and for the file's own code). A method's is its class, as the outline says.
    pub(crate) around: Option<DefId>,
    /// What the def does with its `this` (`08-tc4` §10, step 3c): `Some` for a function declaration, a function expression, and a method or accessor of an
    /// object literal; `None` for a class member, a constructor, an arrow (its `this` is the enclosing def's), a class and a file's code. Read by `eval`
    /// (the body's own `this`, and whether a called method may write the object it is a member of).
    pub(crate) this_uses: Option<Uses>,
    /// The def's own node is an `ArrowFunction` (`08-tc4` §10, step 4d): a property `reset: () => {}` is a def whose node is the arrow. An arrow has no `this` of
    /// its own, so a call of it cannot write the object it is a member of.
    pub(crate) arrow: bool,
    /// What the def's own body returns (TC6 step 3, `09-return-values` §7).
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "read by TC6 step 4's `Expr::Call` evaluation; only the table's tests read it today"
        )
    )]
    pub(crate) returns: Returns,
}

/// What a def returns, as far as the code alone says. A def is read for its **own** `return`s: a function written inside it has its own table.
///
/// Two states, not an `Option`, because "the join of nothing" is a value (a function with no `return` gives data, `10-tc6` §2) and "unknown" is not one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Returns {
    /// The table cannot say: a generator (whatever its `return`s), a def with no body (a signature, `declare`, an overload, an abstract method), a class, and
    /// the file's own code.
    Unknown,
    /// The expression of every `return e` in source order (`return;` is `Expr::Undefined`), or, for an arrow whose body is an expression, that expression. Empty
    /// when the body has no `return`: the function falls off its end, which is not modelled.
    Of(Box<[Expr]>),
}

impl Flow {
    /// The row of the variable whose name starts at `at` (`vars` is sorted by `at`, so a binary search).
    pub(crate) fn var_index(&self, at: u32) -> Option<usize> {
        self.vars.binary_search_by_key(&at, |var| var.at).ok()
    }

    /// The row of the def's own parameter `index`.
    pub(crate) fn param_var(&self, index: u32) -> Option<usize> {
        self.vars.iter().position(|var| var.param == Some(index))
    }
}

/// A variable as a number: the def that declares it (a def of the outline, or the file's own code: `DefId` with no index) and where its name starts in the
/// file (the start of the name's own span). Good while the program is loaded, as `DefId` is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct VarId {
    pub(crate) def: DefId,
    pub(crate) at: u32,
}

impl VarId {
    /// The `this` of `def` as a variable a nested def captures (TC5 step 4b): no name starts at `u32::MAX`, so it is never a row.
    pub(crate) fn this_of(def: DefId) -> VarId {
        VarId { def, at: u32::MAX }
    }

    /// Whether this is a `this_of`, not a variable with a row.
    pub(crate) fn is_this(self) -> bool {
        self.at == u32::MAX
    }
}

/// One variable the def declares (`07-tc3` §2).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Var {
    /// Where its name starts in the file: with the table's own def, its `VarId`.
    pub(crate) at: u32,
    /// `Some(i)`: the def's own parameter `i` (a place in `Flow::params`).
    pub(crate) param: Option<u32>,
    /// Its type can hold a function, an object or an instance (`holds_only_data` is false), as `Param::capable`.
    pub(crate) capable: bool,
    /// Every expression assigned to it, in source order, the initializer first. Read for every row: a capable one as it is, one that is not by `as_data_typed`
    /// (D69, `08-tc4` §10, step 4e-b).
    pub(crate) assigned: Box<[Expr]>,
    /// Assigned somewhere in a way the table does not model. Said only when `capable`; `false` otherwise (a row that is not capable is closed by `as_data_typed`).
    pub(crate) open: bool,
    /// What the body does with the variable's value (`08-tc4` §5). Read only when `capable`; default otherwise.
    pub(crate) uses: Uses,
}

/// What the body does with a variable's value, as far as the trust rule asks (`08-tc4` §5): read by the table, decided by step 3b. All `false` and empty
/// when the variable is only read in allowed ways.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Uses {
    /// A use the rule does not allow: a write through it, a store, a return, a library or unknown callee it is given to, anything not listed.
    pub(crate) escapes: bool,
    /// Given as argument `i` to a call whose callee the engine names as project functions (each `(def, i)`), or as a JSX attribute's value to a component
    /// named so (`(component, 0)`). Sorted, no repeats.
    pub(crate) passed: Box<[(DefId, u32)]>,
    /// Second names: the variables whose value is this one or one of its members (`const o = x`, `y = x`, `const { a } = x`). Sorted, no repeats.
    pub(crate) names: Box<[VarId]>,
    /// A method is called on it (`x.k()`, `x.a.k()`): it is `this` there (Q-TC9).
    pub(crate) receiver: bool,
    /// The names of the methods called on it, one per chain that is the callee of a call: the chain's **last** access (`x.m()` and `x.a.m()` give `m`,
    /// `x["m"]()` gives `m`, a private name keeps its `#`). Sorted, no repeats. Step 4d: only a method that is called can write through `this`.
    pub(crate) called: Box<[Box<str>]>,
    /// A method is called on it by a name the table cannot read (`x[k]()`).
    pub(crate) called_any: bool,
    /// A row of a file's own code that the file exports.
    pub(crate) exported: bool,
}

/// A place where the body hands a function over without calling it (D22): a name in a hand-over position, or a def written there.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct HandedFlow {
    /// The span of the name (or of the written def's name, or of a literal member's key), in the file.
    pub(crate) at: Option<Span>,
    pub(crate) value: Expr,
    /// Written inside an expression (a named function expression, a member of a literal), not named.
    pub(crate) written: bool,
}

/// One parameter of a declaration (`06-tc2` §2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Param {
    /// `...rest`.
    pub(crate) rest: bool,
    /// Declared by a plain name (`cb`), not a binding pattern (`{ onClose }`): only such a parameter is ever an `Expr::Param`.
    pub(crate) named: bool,
    /// The default's expression, read in this def's own table (so a default naming an earlier parameter is `Param(j)`).
    pub(crate) default: Option<Expr>,
    /// The body writes the parameter (`cb = cb || noop`), in a nested def or an anonymous function too. Looked for only when the parameter is named and
    /// capable; `false` on the others (they are never in a key).
    pub(crate) assigned: bool,
    /// Its declared type can hold a function, an object or an instance (`holds_only_data` is false). A binding pattern is not capable until TC4.
    pub(crate) capable: bool,
    /// For a **pattern** parameter only: `names` is every variable of its pattern (nested patterns included). A named parameter's uses are its row's in
    /// `Flow::vars`; this is default for it.
    pub(crate) uses: Uses,
}

/// A site of the body, read.
#[derive(Debug)]
pub(crate) struct SiteFlow {
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "kept for the table's tests, which print a site by its place; no phase reads it"
        )
    )]
    pub(crate) span: Span,
    /// What the site is: a `new` and a JSX tag construct a class held by a value, a call does not (TC4 step 7).
    pub(crate) kind: FlowKind,
    pub(crate) callee: Expr,
    /// For a call whose callee is a property access (`r.m()`, `r?.m()`, `r["m"]()`): the receiver, and the name called. `None` for every other site and kind.
    pub(crate) receiver: Option<Receiver>,
    /// `Some` for a call or a `new` (its arguments) and for JSX (one `Expr::Object`: the attributes, TC4). `None` for the other kinds: **not read**, which a
    /// later phase takes as unknown, never as "no argument".
    pub(crate) args: Option<Box<[Arg]>>,
    /// The innermost anonymous function whose span holds the site.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "kept for TC7, which gives the calls of an anonymous function their own context; only the table's tests read it today"
        )
    )]
    pub(crate) anon: Option<u32>,
}

/// The object of a call's callee when the callee is a property access (`r.m()`, `r?.m()`, `r["m"]()`), TC5.
#[derive(Debug)]
pub(crate) struct Receiver {
    /// `r`, as `expr_of` writes it.
    pub(crate) expr: Expr,
    /// The name called: the property's name as the table reads one (a private name keeps its `#`; an element access, its string key).
    pub(crate) name: Box<str>,
}

/// Where, in a site, a type question is asked (`Sem::static_class_at`): the object of the call's callee, or one of its arguments (TC5 step 6b).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Slot {
    /// `r` in `r.m()`.
    Receiver,
    /// The i-th argument.
    Arg(usize),
}

/// What a site is, as far as the layer tells them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FlowKind {
    Call,
    New,
    Jsx,
    Tagged,
    Decorator,
    Accessor,
    /// `super(…)`: a call of the base class's constructor (TC5: its `this` is the caller's).
    Super,
}

/// What a member name is on an instance of a project class (`09-tc5` §9 row 4), as `Sem::member_of_class` answers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MemberOf {
    /// A def with a body: the class's own, or the nearest base class's.
    Def(DefId),
    /// Declared with no body (abstract, ambient, a field with no function), or more than one def: not guessed.
    Signature,
    /// A non-static class property whose initializer is this def (TC5 step 4c, D75): the function it starts as. What the field holds later is
    /// `Sem::field_functions`'s.
    Field(DefId),
    /// Declared by a library (the bundled libraries, a package).
    External,
    /// No such member.
    Nothing,
}

/// One argument of a call.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Arg {
    pub(crate) value: Expr,
    /// `...xs`: `value` is what is spread, and it is not one argument.
    pub(crate) spread: bool,
}

/// An anonymous function written in a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AnonFlow {
    pub(crate) span: Span,
    /// An `ArrowFunction`; `false` is a `FunctionExpression`, which has a `this` of its own (`08-tc4` §10, step 4d).
    pub(crate) arrow: bool,
}

/// What an expression is, as far as the code alone says. `Member`, `Object`, `Omit` and `Default` are TC4's (`08-tc4` §2): the table reads them, and no reader
/// gives them a value before step 2. Later phases add the others (`New`, `This`, `Call`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Expr {
    /// Anything not below.
    Unknown,
    /// A literal and the other forms of `03-design.md` §3's table: nothing callable.
    Data,
    /// Nothing: `void …` (always `undefined`), or the global `undefined`. A value that is **not passed**, as far as a default is concerned, which
    /// `Data` is not (the review before TC3, §1.1).
    Undefined,
    /// A name or a function the checker resolves to a project def with a body.
    Def(DefId),
    /// The i-th parameter of this def's own declaration (the place in `Flow::params`).
    Param(u32),
    /// The i-th anonymous function of this body.
    Anon(u32),
    /// A name of a variable: of this def, or of a def around it (the file's code included).
    Var(VarId),
    /// One of these: `c ? a : b`, `a || b`, `a ?? b`, `a && b`, a name with several functions. Never nested, never a member twice, always two or more.
    OneOf(Box<[Expr]>),
    /// `x.k`, `x?.k`, `x["k"]` (a string literal): the member `k` of what `x` is. Never of `Unknown` (that is `Unknown`).
    Member(Box<Expr>, Box<str>),
    /// An object literal, or the attributes of a JSX element: its parts in source order (`08-tc4` §2).
    Object(Box<[Part]>),
    /// `...rest` in an object pattern: what `x` is without the members named before it in the pattern. Never of `Unknown`.
    Omit(Box<Expr>, Box<[Box<str>]>),
    /// A pattern element's `= d`: `x`, or `d` where `x` is nothing (`undefined`).
    Default(Box<Expr>, Box<Expr>),
    /// A name the checker resolves to a project class (TC4 step 7): constructed by `new` and by a JSX tag, never called.
    Class(DefId),
    /// `new X(…)`: an instance of what `X` is (TC5). `X` is the callee expression; never `Unknown` (that is `Unknown`).
    New(Box<Expr>),
    /// `this`: the receiver of `def`, the nearest def around it that has a `this` of its own (TC5, `09-tc5` §9 row 6).
    This(DefId),
    /// `x.k` where the engine names exactly one function and it is the initializer of a non-static class property (TC5 step 4c, D75): the field's function, which the
    /// constructors may replace. Without `INSTANCES` it is `Def(init)`.
    Field(Box<FieldRead>),
    /// A call written as a value (`f(x)`, `a.b()`, `f?.()`), the i-th site of this def's `Flow::sites` (TC6 step 3). What the call returns is the layer's to ask
    /// (step 4); until then every reader treats it as `Unknown`. `new`, `super(…)`, a tagged template and a JSX element are not this.
    Call(u32),
}

/// An access that names a class field's initializer (`Expr::Field`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FieldRead {
    /// The object read from, as `expr_of` writes it.
    pub(crate) object: Expr,
    /// The property's name.
    pub(crate) name: Box<str>,
    /// The class that declares the field.
    pub(crate) class: DefId,
    /// The def that is the field's initializer.
    pub(crate) init: DefId,
}

/// The functions a class field holds (`Sem::field_functions`, D75), each sorted with no repeats.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FieldFunctions {
    /// What the field holds once every constructor of the chain has run: the initializer, or what the last certain write gave and the maybe writes after it.
    pub(crate) last: Box<[DefId]>,
    /// Every function the field can hold at any point of a construction, a method it replaced included: read by `walk::gives` alone.
    pub(crate) all: Box<[DefId]>,
    /// `last` may hold a function the layer did not follow.
    pub(crate) unfollowed: bool,
}

/// One part of an `Expr::Object`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// `k: e`, a shorthand `k`, a method `k() {}` (its def), a JSX attribute.
    Named(Box<str>, Expr),
    /// `...e` in a literal, `{...e}` in JSX.
    Spread(Expr),
    /// A member the table cannot name: a computed key, a getter, a setter. The object is then not complete.
    Unnamed,
}
