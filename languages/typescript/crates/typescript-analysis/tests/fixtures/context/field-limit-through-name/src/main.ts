export {};
function first() {}
function real() {}
class W { write = () => { first(); }; constructor() { this.write = real; } }
function go(w: W) { const f = w.write; f(); }
function main() { go(new W()); }
