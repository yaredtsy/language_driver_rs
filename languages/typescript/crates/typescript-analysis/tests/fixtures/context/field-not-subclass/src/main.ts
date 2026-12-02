export {};
function first() {}
function real() {}
class W { write = () => { first(); }; }
class X { write = () => { real(); }; }
function go(w: W) { w.write(); }
function main() { go(new X()); }
