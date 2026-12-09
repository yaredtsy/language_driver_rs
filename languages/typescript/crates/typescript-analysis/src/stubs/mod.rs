//! Library behaviour written as data rows (S1: the words, the reader of a sentence and of a file, the shipped files, `Stubs`).

mod model;
mod parse;
mod place;
mod shipped;

pub(crate) use model::{Row, Source, TargetKind};
pub use model::{StubFile, StubProblem, StubProblemKind, Stubs, UnreadSentence};
