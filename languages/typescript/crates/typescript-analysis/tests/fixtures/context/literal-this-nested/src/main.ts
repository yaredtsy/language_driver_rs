export {};
function save() {}
function other() {}
interface O { f(): void; run(): void; }
function main() { ({ f: save, run() { this.f = other; const go = () => this.f(); go(); } } as O).run(); }
