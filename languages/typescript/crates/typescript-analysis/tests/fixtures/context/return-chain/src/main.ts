// return-chain: a value three calls deep (policy.md row `return-chain`)
declare function log(): void;
function work() {
    log();
}
function c(): () => void {
    return work;
}
function b(): () => void {
    return c();
}
function a(): () => void {
    return b();
}
function main() {
    a()();
}
