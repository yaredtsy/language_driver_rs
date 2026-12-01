export {};
function first() {}
function real() {}
declare function make(): () => void;
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { write = () => { first(); }; swap() { this.write = real; } }
function main() { const w = new W(); w.swap(); emit(w); }
