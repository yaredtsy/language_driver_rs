// return-cycle: two functions whose results go round a cycle, asked from each entry (policy.md row `return-cycle`)
declare function x(): void;
declare function y(): void;
function work() {
    x();
}
function other() {
    y();
}
function a(n: number): () => void {
    return n ? b(n - 1) : work;
}
function b(n: number): () => void {
    return n ? a(n - 1) : other;
}
function mainA() {
    a(2)();
}
function mainB() {
    b(2)();
}
