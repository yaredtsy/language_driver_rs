//! Library behaviour written as data rows (S1: the words, the reader of a sentence and of a file, the shipped files, `Stubs`).

mod model;
mod parse;
mod place;
mod report;
mod shipped;

pub(crate) use model::{
    Base, Flow, Origin, Place, Plain, Row, Sentence, Source, Target, TargetKind, Wraps,
};
pub use model::{StubProblem, StubProblemKind, Stubs};
pub use report::{MissingStub, StubClash, StubFile, StubReport, StubRow, StubState};
