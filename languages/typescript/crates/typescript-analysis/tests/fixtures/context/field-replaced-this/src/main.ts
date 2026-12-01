export {};
function first() {}
function real() {}
declare function make(): () => void;
interface Writer { write(): void; }
function emit(w: Writer) { w.write(); }
class Ink { done: () => void = () => { first(); }; constructor() { this.done = real; } stop() { this.done(); } }
function main() { new Ink().stop(); }
