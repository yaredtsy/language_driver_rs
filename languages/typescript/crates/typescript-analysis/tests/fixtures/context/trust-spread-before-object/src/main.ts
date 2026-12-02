export {};
function f() {}
function other() {}
function g(a: unknown, b: unknown, c: { onDone: () => void }) { c.onDone = other; }
function main(pair: [unknown, unknown]) {
    const o: { onDone: () => void } = { onDone: f };
    g(...pair, o);
    o.onDone();
}
