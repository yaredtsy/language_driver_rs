//! The words of a stub sentence, as data. Nothing here reads text: `place.rs` does.

use std::fmt;

/// Which kind of row a sentence belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TargetKind {
    /// `[[function]]`: describes a call of the function.
    Function,
    /// `[[type]]`: describes any value of a library type; its only base is `this`.
    Type,
}

/// What a row is about: the part of a row that decides which sentences make sense.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) kind: TargetKind,
    pub(crate) package: Box<str>,
    /// The module, as an import writes it.
    pub(crate) module: Box<str>,
    /// `"Service.of"` is `["Service", "of"]`.
    pub(crate) name: Vec<Box<str>>,
    /// How many `()` end the name: 0 for `fn`, 1 for `fn()`.
    pub(crate) calls: u32,
}

/// A base that holds no other place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Plain {
    Arg(u32),
    This,
    Return,
    /// `outer.argN`: an argument of the call before (a curried call).
    Outer(u32),
}

/// Where a place starts. `key(key(…))` has no value of this type, so no later code can meet one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Base {
    Plain(Plain),
    Key(Plain),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Return,
    Param(u32),
    Result,
    Member(Box<str>),
}

/// Where a value is, seen from one call of the function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) base: Base,
    pub(crate) steps: Vec<Step>,
}

/// `from -> to`: the value at `from` is also at `to`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Flow {
    pub(crate) from: Place,
    pub(crate) to: Place,
}

/// `outer wraps inner`: the function at `outer` calls the one at `inner` with the arguments it was given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Wraps {
    pub(crate) outer: Place,
    pub(crate) inner: Place,
}

/// A sentence of one of the three fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Sentence {
    Flow(Flow),
    Wraps(Wraps),
    /// The function does not write a member of the object at this place.
    Keeps(Place),
}

/// Where a row came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// Compiled into the analyzer.
    Shipped,
    /// Given by the user.
    User,
}

/// Which file and line a row was read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Origin {
    pub(crate) file: Box<str>,
    /// The line of the row's `[[function]]` / `[[type]]` header, counted from 1.
    pub(crate) line: u32,
    pub(crate) source: Source,
}

/// One row of a stub file: what is said about one function or type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) target: Target,
    pub(crate) origin: Origin,
    pub(crate) flow: Vec<Flow>,
    pub(crate) wraps: Vec<Wraps>,
    pub(crate) keeps: Vec<Place>,
}

/// What was wrong in a stub file, and where. `line` and `column` count from 1; a column counts characters.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub(crate) struct StubProblem {
    pub(crate) origin: String,
    pub(crate) line: u32,
    pub(crate) column: u32,
    pub(crate) what: StubProblemKind,
}

/// What was wrong with one sentence, or with the file. The variants are named by what is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub(crate) enum StubProblemKind {
    /// The text is not TOML, or has a field this format does not know, or lacks one it requires. `toml`'s own message.
    FileNotReadable { message: Box<str> },
    /// `format` is not 1: a newer file is never half-read.
    UnsupportedFormat { found: i64 },
    /// A `name` that is not `segment ( "." segment )* ( "()" )*`.
    BadRowName,
    /// The text does not follow the grammar; reading stopped at this byte of the sentence.
    NotASentence { offset: usize },
    /// `this` in a `[[function]]` row whose name has no dot: there is no receiver.
    ThisWithoutReceiver,
    /// A `[[type]]` row has one place, `this` (and `key(this)`); anything else has no meaning there.
    TypeRowBaseNotThis,
    /// `outer.argN` in a row whose name does not end in `()`: there is no call before.
    OuterWithoutEarlierCall,
    /// A flow that ends at `argN`, `outer.argN` or `this` with no step: a call cannot change what its caller holds.
    FlowIntoCallerPlace,
    /// `key(…)` inside `key(…)`, a step inside `key(…)`, or a step after it: a key is a name written at the call and holds one value.
    KeyNotABareBase,
    /// `wraps` or `keeps` with a `key(…)`: not a sentence about a function or an object.
    KeyInWrapsOrKeeps,
}

impl fmt::Display for Plain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Plain::Arg(n) => write!(f, "arg{n}"),
            Plain::This => f.write_str("this"),
            Plain::Return => f.write_str("return"),
            Plain::Outer(n) => write!(f, "outer.arg{n}"),
        }
    }
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Step::Return => f.write_str("return"),
            Step::Param(n) => write!(f, "param{n}"),
            Step::Result => f.write_str("result"),
            Step::Member(name) => write!(f, "member({name})"),
        }
    }
}

impl fmt::Display for Place {
    /// The one spelling: no spaces, steps joined by dots.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.base {
            Base::Plain(p) => write!(f, "{p}")?,
            Base::Key(p) => write!(f, "key({p})")?,
        }
        for step in &self.steps {
            write!(f, ".{step}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Sentence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Sentence::Flow(Flow { from, to }) => write!(f, "{from} -> {to}"),
            Sentence::Wraps(Wraps { outer, inner }) => write!(f, "{outer} wraps {inner}"),
            Sentence::Keeps(place) => write!(f, "{place}"),
        }
    }
}
