export {};
function first() {}
function real() {}
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { write = () => { first(); }; z = [1].map(() => { emit(this); return 1; }); constructor() { this.write = real; } }
function main() { emit(new W()); }
