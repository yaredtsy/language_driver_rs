export {};
function first() {}
function real() {}
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { readonly write = () => { first(); }; constructor() { (this as any).write = real; } }
function main() { emit(new W()); }
