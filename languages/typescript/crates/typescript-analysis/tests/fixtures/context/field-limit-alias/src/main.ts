export {};
function first() {}
function real() {}
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { write = () => { first(); }; constructor() { const self = this; self.write = real; } }
function main() { emit(new W()); }
