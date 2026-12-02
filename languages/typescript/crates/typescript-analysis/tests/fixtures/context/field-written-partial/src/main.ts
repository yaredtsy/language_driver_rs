export {};
function first() {}
function real() {}
declare const c: boolean;
declare function make(): () => void;
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { write = () => { first(); }; constructor() { this.write = c ? real : make(); } }
function main() { emit(new W()); }
