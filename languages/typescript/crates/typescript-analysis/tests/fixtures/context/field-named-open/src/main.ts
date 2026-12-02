export {};
function first() {}
function real() {}
declare function make(): W;
class W { write = () => { first(); }; constructor() { this.write = real; } }
function go(w: W) { w.write(); }
function main() { go(make()); }
