// A marker on an `impl` block is the impl's: it is not its methods', and theirs is not its (RS1 §9.4).

/// ID: impl-line
impl S {
    /// ID: method-line
    fn marked(&self) {}

    fn unmarked(&self) {}
}

/** ID: impl-block */
impl Display for S {
    fn fmt(&self) {}
}

/// Only the impl is marked.
///
/// ID: impl-only
#[cfg(all())]
impl Only for S {
    fn first(&self) {}
}

impl Method for S {
    /// ID: method-only
    fn only(&self) {}
}

// ID: a-plain-comment-is-no-marker
impl Plain for S {
    //! ID: an-inner-doc-is-not-read
    fn inner(&self) {}
}
