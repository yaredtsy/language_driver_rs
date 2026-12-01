export {};
function first() {}
function real() {}
declare const c: boolean;
class W { write = () => { first(); }; constructor() { if (c) this.write = real; } }
function go(w: W) { w.write(); }
function main() { go(new W()); }
