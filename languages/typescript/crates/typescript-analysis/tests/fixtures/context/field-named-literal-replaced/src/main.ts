export {};
function first() {}
function real() {}
function second() {}
class W { write = () => { first(); }; constructor() { this.write = real; } }
function go(w: W) { w.write(); }
function main() { go({ write: second }); }
