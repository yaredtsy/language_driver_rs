export {};
function first() {}
function real() {}
declare function make(): () => void;
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { write = () => { first(); }; }
function main() { emit(new W()); }
