export {};
function first() {}
function real() {}
function second() {}
class W { write = () => { first(); }; constructor() { this.write = real; } }
class X { write = () => { second(); }; }
function go(w: W) { w.write(); }
function main() { go(new X()); }
