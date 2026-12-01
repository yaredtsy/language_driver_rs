export {};
function first() {}
function real() {}
class W { write = () => { first(); }; constructor() { this.write = real; } }
function run(f: () => void) { f(); }
function main() { run(new W().write); }
