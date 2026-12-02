export {};
function first() {}
function real() {}
class W { write = () => { first(); }; }
function go(w: W) { w.write(); }
function main() { go({ write: real }); }
