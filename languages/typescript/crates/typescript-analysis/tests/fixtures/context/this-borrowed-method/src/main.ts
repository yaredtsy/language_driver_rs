export {};
function f() {}
function g() {}
class K {
    cb: () => void = f;
    run() { this.cb = g; this.cb(); }
}
const k = new K();
function main() {
    const o = { cb: f, run: k.run };
    o.run();
}
