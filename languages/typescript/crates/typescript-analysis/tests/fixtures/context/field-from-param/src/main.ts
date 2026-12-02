export {};
function first() {}
function real() {}
declare function make(): () => void;
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { write = () => { first(); }; constructor(r: () => void) { this.write = r; } }
function main() { emit(new W(real)); }
