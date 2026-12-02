export {};
function first() {}
function real() {}
declare function make(): () => void;
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { write = () => { first(); }; }
class E extends W { constructor() { super(); this.write = real; } }
function main() { emit(new E()); }
