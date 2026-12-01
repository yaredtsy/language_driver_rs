export {};
function first() {}
function real() {}
declare function make(): () => void;
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class W implements Writer { write = () => { first(); }; constructor(flag: boolean) { if (flag) return; this.write = real; } }
function main(flag: boolean) { emit(new W(flag)); }
