export {};
function first() {}
function real() {}
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W { static write = () => { first(); }; }
W.write = real;
function main() { W.write(); }
