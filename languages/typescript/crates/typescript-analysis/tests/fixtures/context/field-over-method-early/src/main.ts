export {};
function first() {}
function real() {}
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { constructor() { emit(this); } write() { first(); } }
class E extends W { override write = () => { real(); }; }
function main() { new E(); }
