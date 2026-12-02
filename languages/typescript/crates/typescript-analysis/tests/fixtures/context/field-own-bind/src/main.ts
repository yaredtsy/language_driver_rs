export {};
declare const c: boolean;
class Registry { bind(owner: object): () => void { return () => {}; } }
function first() {}
function real() {}
class W { write = () => { first(); }; constructor(registry: Registry) { this.write = c ? real : registry.bind(this); } }
function go(w: W) { w.write(); }
function main() { go(new W(new Registry())); }
