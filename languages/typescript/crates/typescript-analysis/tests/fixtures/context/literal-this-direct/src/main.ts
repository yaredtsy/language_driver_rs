export {};
function save() {}
function other() {}
interface O { f(): void; run(): void; }
function main() { ({ f: save, run() { this.f = other; this.f(); } } as O).run(); }
