export {};
function first() {}
function real() {}
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { write = () => { first(); }; constructor(v = run(this)) { this.write = real; } }
function run(w: Writer) { emit(w); return 1; }
function main() { emit(new W()); }
