// return-captured: a nested def that returns a variable it captures (policy.md row `return-captured`)
declare function flush(): void;
function make(onDone: () => void): () => () => void {
    const get = () => onDone;
    return get;
}
function done() {
    flush();
}
function main() {
    make(done)()();
}
