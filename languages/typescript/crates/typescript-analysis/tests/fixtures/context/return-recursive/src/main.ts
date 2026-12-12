// return-recursive: a function whose result is its own result or a def (policy.md row `return-recursive`)
declare function log(): void;
function leaf() {
    log();
}
function build(n: number): () => void {
    return n ? build(n - 1) : leaf;
}
function main() {
    build(3)();
}
