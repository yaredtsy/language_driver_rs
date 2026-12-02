export {};
function first() {}
function real() {}
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { write = () => { first(); }; set a(v: number) { emit(this); } constructor() { this.a = 1; this.write = real; } }
function main() { emit(new W()); }
