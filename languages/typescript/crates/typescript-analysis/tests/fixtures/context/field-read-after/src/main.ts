export {};
function first() {}
function real() {}
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { write = () => { first(); }; constructor() { this.write = real; (this as Writer).write(); } }
function main() { new W(); }
