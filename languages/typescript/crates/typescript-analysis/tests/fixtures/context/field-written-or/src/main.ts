export {};
function first() {}
function real() {}
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { write = () => { first(); }; constructor(o: { w?: () => void }) { this.write = o.w ?? real; } }
function main() { emit(new W({})); }
