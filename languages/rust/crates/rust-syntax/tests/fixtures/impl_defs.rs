// An `impl` block is a def (RS1 §9, D74): one impl per row. It is the parent of its items and adds nothing to their names.

// an impl above its struct: the struct keeps occurrence 0, the impl has a name of its own
impl Order {
    const LIMIT: u8 = {
        fn helper() {}
        3
    };
    fn new() -> Order {
        Order
    }
}

struct Order;

// a trait impl; the trait's module prefix is not in the name
impl fmt::Display for Order {
    fn fmt(&self) {}
}

// a generic self type
impl<T> Stack<T> {
    fn push(&mut self, item: T) {}
}

// a generic trait, and a generic self type behind a module prefix
impl From<io::Error> for a::Cause<b::Item> {
    fn from(error: io::Error) -> Self {
        todo!()
    }
}

// a module prefix on the self type
impl a::b::Deep {
    fn at_path(&self) {}
}

// self types that are not paths: no angle brackets are added to the impl's own name
impl<T> [T] {
    fn first_one(&self) {}
}

impl dyn Tr {
    fn on_dyn(&self) {}
}

impl Tr for &Order {
    fn on_ref(&self) {}
}

// a blanket impl
impl<T: Display> Tr for T {
    fn blanket(&self) {}
}

// no items: a def with no children
impl Child for A {}

// `unsafe`, `!`, the impl's own generics and its `where` clause are not in the name
unsafe impl<'a, T> Send for Wrapper<'a, T> where T: Sync {}

impl !Unpin for Order {}

mod m {
    impl S {
        fn in_module(&self) {}
    }
}

fn function() {
    impl S {
        fn in_function(&self) {}
    }
}

impl Outer {
    fn method(&self) {
        impl Local {
            fn deep(&self) {}
        }
        fn inner() {}
    }

    // not legal Rust, but it parses: what is in it is named as without the block, and only its parent is the impl
    const _: () = {
        fn hidden() {}
        impl Hidden {
            fn m() {}
        }
    };
}

// twins: two impls that spell one header
impl Twin {
    fn m() {}
}

impl Twin {
    fn m() {}
}
