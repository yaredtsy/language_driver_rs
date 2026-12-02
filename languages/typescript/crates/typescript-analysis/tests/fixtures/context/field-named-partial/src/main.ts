export {};
declare const c: boolean;
declare function make(): () => void;
function first() {}
function real() {}
class W { write = () => { first(); }; constructor() { this.write = c ? real : make(); } }
function go(w: W) { w.write(); }
function main() { go(new W()); }
