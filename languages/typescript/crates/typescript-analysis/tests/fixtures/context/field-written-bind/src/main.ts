export {};
function first() {}
function real() {}
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { write = () => { first(); }; a() {} constructor() { this.a = this.a.bind(this); this.write = real.bind(null); } }
function main() { emit(new W()); }
