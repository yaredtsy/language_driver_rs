export {};
interface Clearable { clear(): void; }
class Bag extends Map<string, number> {}
function empty(c: Clearable) { const k = c.clear; c.clear(); return k; }
function main() { empty(new Bag()); }
