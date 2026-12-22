// return-recursive-member: a cycle read through a member (policy.md row `return-recursive-member`)
declare function log(): void;
type Box = { inner: () => void };
function leaf() {
    log();
}
function make(n: number): Box {
    return n ? { inner: make(n - 1).inner } : { inner: leaf };
}
function main() {
    make(3).inner();
}
