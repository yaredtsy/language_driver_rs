//! Library behaviour written as data rows (S1: the words, the reader of a sentence and of a file, the shipped files, `Stubs`).

mod model;
mod parse;
mod place;
mod report;
mod shipped;

pub(crate) use model::{Base, Flow, Place, Plain, Row, Sentence, Source, TargetKind, Wraps};
pub use model::{StubProblem, StubProblemKind, Stubs};
pub use report::{StubClash, StubFile, StubReport, StubRow, StubState};
