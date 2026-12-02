export {};
function first() {}
function real() {}
class W { write = () => { first(); }; constructor() { this.write = real; } }
class V { write = () => {}; }
declare function make(): W | V;
function go(w: W | V) { w.write(); }
function main() { go(make()); }
