//! What is known on the path to a call (`docs/03-typescript/12-context-layer/03-design.md` §5): built by `Lang::walk` for one body when the context
//! layer is on, and absent when it is off. In TC1 it held the body's table and nothing else; TC2 adds the def and the key the body is walked under.

use std::cell::{Cell, OnceCell, RefCell};
use std::sync::Arc;

use crate::flow::{DefId, Flow};
use crate::key::KeyData;
use crate::value::Value;

/// The key of the counter in `Stats.language` for a write to a variable that the table has no row for (`Flow::unmodelled`): counted once for each, by the
/// body's first walk.
pub(crate) const VARIABLE_WRITE_UNMODELLED: &str = "variable_write_unmodelled";

/// The key of the counter for a site where the engine named a function through a variable and the layer **added** others beside it (D59), once for each such
/// site in each walk: the places where the engine's answer was not the whole value.
pub(crate) const VARIABLE_ADDED_TO_ENGINE: &str = "variable_added_to_engine";

/// The key of the counter for a site whose callee or an argument reads a variable of the body that has more than one source (two assignments, or what was
/// passed and one assignment), once for each such site in each walk. What it counts is the ceiling of step 2b: the sites where the order of the code could
/// make a value narrower than the whole-scope join.
pub(crate) const VARIABLE_ASSIGNED_MORE_THAN_ONCE: &str = "variable_assigned_more_than_once";

/// The key of the counter for a body whose variables did not settle within `eval::MAX_ROUNDS` rounds: they are then all open, and this counts the body once for
/// each context that did it.
pub(crate) const VARIABLE_ROUNDS_CAPPED: &str = "variable_rounds_capped";

/// The key of the counter for a read, in the table of a file's own code, of a variable of another file: one module's value does not read another's (`07-tc3` §5),
/// so it is unknown there. Counted in the walk that solves the file's table.
pub(crate) const MODULE_READS_MODULE: &str = "module_reads_module";

pub(crate) struct Env {
    /// The table of the body being walked (`Sem::flow`).
    pub(crate) flow: Arc<Flow>,
    /// The def whose body it is: what `Expr::Anon` names.
    pub(crate) def: DefId,
    /// What the context's key holds (`Keys::data`): what `Expr::Param` reads. Under the open key, every slot is unknown.
    pub(crate) key: KeyData,
    /// The value of each row of `flow.vars` in this context (`07-tc3` §3): solved together the first time the walk reads a variable (`eval::solve`), then
    /// kept for the walk.
    ///
    /// 🦀 A `OnceCell` is a slot that is empty until the first `get_or_init`, which fills it and gives a shared reference; later calls give the same one.
    /// It is what lets `eval`, which only has `&Env`, compute this once without `&mut`.
    pub(crate) vars: OnceCell<Box<[Value]>>,
    /// Whether `eval::solve` is running on this env now (TC6 step 4): a read of a variable made from inside it (a call's targets are resolved in the middle of a
    /// round, and resolving reads the callee's variables) answers `partial`, since `vars` is still being filled and a second `get_or_init` on it would panic.
    pub(crate) solving: Cell<bool>,
    /// The values of the rows while `solve` runs: `solve` writes each row's value here as it settles it, and a read made from inside it sees the round it is in.
    /// Empty when not solving.
    pub(crate) partial: RefCell<Vec<Value>>,
}

impl Env {
    /// `value` is now row `row`'s value in the solve that is running (`partial`).
    pub(crate) fn publish(&self, row: usize, value: &Value) {
        self.partial.borrow_mut()[row] = value.clone();
    }

    /// An env whose variables are not solved yet.
    pub(crate) fn new(flow: Arc<Flow>, def: DefId, key: KeyData) -> Env {
        Env {
            flow,
            def,
            key,
            vars: OnceCell::new(),
            solving: Cell::new(false),
            partial: RefCell::new(Vec::new()),
        }
    }
}
