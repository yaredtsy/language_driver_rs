export {};
function first() {}
function real() {}
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class B { setup() { emit(this as unknown as Writer); } }
class W extends B implements Writer { write = () => { first(); }; constructor() { super(); super.setup(); this.write = real; } }
function main() { emit(new W()); }
