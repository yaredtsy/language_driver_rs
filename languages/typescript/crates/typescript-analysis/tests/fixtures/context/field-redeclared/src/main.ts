export {};
function first() {}
function real() {}
function second() {}
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { write = () => { first(); }; constructor() { (this as Writer).write(); } }
class E extends W { override write = () => { second(); }; }
function main() { emit(new E()); }
