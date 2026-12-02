export {};
function first() {}
function real() {}
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { write = () => { first(); }; flush() {} constructor() { this.write = () => { this.flush(); }; } }
function main() { emit(new W()); }
