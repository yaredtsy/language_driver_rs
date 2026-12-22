// return-self-object: a function returning an object that holds its own call's result (policy.md row `return-self-object`)
declare function log(): void;
type Err = { cause?: Err };
type Out = { run: () => void; cause?: Out };
function work() {
    log();
}
function wrap(e: Err): Out {
    return { run: work, cause: e.cause ? wrap(e.cause) : undefined };
}
declare const err: Err;
function main() {
    wrap(err).run();
}
