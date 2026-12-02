export {};
function first() {}
function real() {}
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { write() { first(); } }
class E extends W { override write = () => { real(); }; }
function go(w: W) { w.write(); }
function main() { go(new E()); }
