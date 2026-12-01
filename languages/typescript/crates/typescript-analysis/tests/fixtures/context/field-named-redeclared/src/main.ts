export {};
function first() {}
function real() {}
class W { write = () => { first(); }; }
class E extends W { override write = () => { real(); }; }
function go(w: W) { w.write(); }
function main() { go(new E()); }
