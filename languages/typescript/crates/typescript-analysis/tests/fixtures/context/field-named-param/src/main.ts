export {};
function first() {}
function real() {}
class W { write = () => { first(); }; constructor() { this.write = real; } }
function go(w: W) { w.write(); }
function main() { go(new W()); }
