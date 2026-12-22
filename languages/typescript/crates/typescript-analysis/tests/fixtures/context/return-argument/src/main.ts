// return-argument: a callee that returns its argument (policy.md row `return-argument`)
declare function save(): void;
function ident(x: () => void): () => void {
    return x;
}
function handler() {
    save();
}
function main() {
    ident(handler)();
}
