export {};
interface Clearable { clear(): void; }
class Bag extends Map<string, number> {}
function empty(c: Clearable) { c.clear(); }
function main() { empty(new Bag()); }
