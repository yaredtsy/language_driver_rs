//! Not API. A measure of what asks for a value (TC6 step 5c, `09-return-values` §11.2): for each `Ask::returns` that **walked** a context, the read of the asking walk
//! that caused it, and whether the context's final value holds something callable. Compiled only with the feature `__testing`; without it every function here is
//! an empty one, so a build for use has no probe. Counted per thread, taken once per request by `calls::graph_and_walk`.

#[cfg(feature = "__testing")]
mod on {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;

    use crate::flow::DefId;
    use crate::key::KeyId;
    use crate::value::Value;

    thread_local! {
        static ORIGIN: Cell<&'static str> = const { Cell::new("other") };
        static WALKS: Cell<u64> = const { Cell::new(0) };
        static ASKED: RefCell<Vec<(&'static str, DefId, KeyId)>> = const { RefCell::new(Vec::new()) };
        static LAST: RefCell<std::collections::HashMap<(DefId, KeyId), bool>> = RefCell::new(std::collections::HashMap::new());
    }

    /// While this lives the origin of an ask is `what`; the one before is put back.
    pub(crate) struct Scope(&'static str);

    pub(crate) fn scope(what: &'static str) -> Scope {
        Scope(ORIGIN.replace(what))
    }

    impl Drop for Scope {
        fn drop(&mut self) {
            ORIGIN.set(self.0);
        }
    }

    pub(crate) fn walked() {
        WALKS.set(WALKS.get() + 1);
    }

    pub(crate) fn walks() -> u64 {
        WALKS.get()
    }

    pub(crate) fn asked(walks_before: u64, def: DefId, key: KeyId) {
        if WALKS.get() != walks_before {
            ASKED.with(|asked| asked.borrow_mut().push((ORIGIN.get(), def, key)));
        }
    }

    /// Whether a value holds something that can run or hold members: a function, a class, an object or an instance.
    pub(crate) fn callable(value: &Value) -> bool {
        value
            .known()
            .iter()
            .any(|one| !matches!(one, crate::value::One::Undefined))
    }

    /// The last value a walk of `(def, key)` gave: the final one, since the last walk of a context is its final.
    pub(crate) fn gave(def: DefId, key: KeyId, values: &[Value]) {
        let callable = values.iter().any(callable);
        LAST.with(|last| last.borrow_mut().insert((def, key), callable));
    }

    /// `(origin, ended callable)` counts since the last `take`; clears.
    pub(crate) fn take() -> BTreeMap<(String, bool), u64> {
        let mut found = BTreeMap::new();
        let asked = ASKED.take();
        LAST.with(|last| {
            let last = last.borrow();
            for (origin, def, key) in asked {
                let callable = last.get(&(def, key)).copied().unwrap_or(false);
                *found.entry((origin.to_owned(), callable)).or_default() += 1;
            }
        });
        LAST.with(|last| last.borrow_mut().clear());
        found
    }
}

#[cfg(feature = "__testing")]
pub(crate) use on::*;

#[cfg(not(feature = "__testing"))]
mod off {
    pub(crate) struct Scope;
    pub(crate) fn scope(_what: &'static str) -> Scope {
        Scope
    }
}

#[cfg(not(feature = "__testing"))]
pub(crate) use off::*;
