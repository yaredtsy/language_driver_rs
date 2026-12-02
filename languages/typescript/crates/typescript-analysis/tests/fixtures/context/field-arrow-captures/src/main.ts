export {};
function make(cb: () => void) {
    class W { write = () => cb(); }
    const w = new W();
    w.write();
}
function a() {}
function b() {}
function main() { make(a); make(b); }
