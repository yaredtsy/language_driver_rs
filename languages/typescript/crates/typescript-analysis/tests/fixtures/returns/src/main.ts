// What a call's value is (TC6 step 4): cases that are not rows of the policy table, each read by `tests/returns.rs`.
declare function mark(): void;
function leaf() {
    mark();
}

// a function that returns a call of itself or `leaf`: its value is `leaf`, found through the value so far of its own context (nothing yet = data)
function build(n: number): () => void {
    return n ? build(n - 1) : leaf;
}
function throughRecursion() {
    build(3)();
}

// a variable whose value is a call of itself: `x` holds `f` and what `f` returns, found by the body's rounds
function f(): () => void {
    return leaf;
}
function selfCall() {
    let x: any = f;
    x = x();
    x();
}

// a site read from two expressions: `pair()` is resolved once for the walk
function pair(): { a: () => void; b: () => void } {
    return { a: leaf, b: leaf };
}
function twice() {
    const first = pair().a;
    const second = pair().b;
    first();
    second();
}

// a parameter that only reaches a `return`, inside an object: the return is what makes it part of the key
function boxed(x: () => void): { f: () => void } {
    return { f: x };
}
function throughBox() {
    boxed(leaf).f();
}

// a member of a parameter, only returned
function member(o: { f: () => void }): () => void {
    return o.f;
}
function throughMember() {
    member({ f: leaf })();
}

// a parameter reached only by an expression-bodied arrow, a conditional, a `??`: the cases a hand-over might not cover
const ident = (x: () => void): (() => void) => x;
function throughArrow() {
    ident(leaf)();
}
function pick(c: boolean, x: () => void, other: () => void): () => void {
    return c ? x : other;
}
function throughConditional() {
    pick(true, leaf, leaf)();
}
function orElse(x: (() => void) | undefined, other: () => void): () => void {
    return x ?? other;
}
function throughCoalesce() {
    orElse(leaf, leaf)();
}
