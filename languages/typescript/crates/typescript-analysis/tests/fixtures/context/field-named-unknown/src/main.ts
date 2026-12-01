export {};
function first() {}
function real() {}
declare function make(): () => void;
class W { write = () => { first(); }; constructor() { this.write = make(); } }
function go(w: W) { w.write(); }
function main() { go(new W()); }
