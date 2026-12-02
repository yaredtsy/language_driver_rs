export {};
function first() {}
function real() {}
class W { write = () => { first(); }; constructor() { this.write = real; } go() { this.write(); } }
function main() { new W().go(); }
