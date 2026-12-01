export {};
function first() {}
function real() {}
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { write = () => { first(); }; use() { emit(this); return 1; } constructor() { this.write = (real as (n?: number) => void).bind(null, this.use()); } }
function main() { emit(new W()); }
