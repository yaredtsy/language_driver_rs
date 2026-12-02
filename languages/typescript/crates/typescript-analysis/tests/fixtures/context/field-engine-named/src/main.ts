export {};
function first() {}
function real() {}
declare function make(): () => void;
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W { write = () => { first(); }; constructor() { this.write = real; } }
function main() { new W().write(); }
