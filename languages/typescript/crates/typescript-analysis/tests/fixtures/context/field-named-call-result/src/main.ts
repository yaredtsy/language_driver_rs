export {};
function first() {}
function real() {}
declare function make(): W;
class W { write = () => { first(); }; constructor() { this.write = real; } }
function main() { make().write(); }
