export {};
type Ctor = new (...args: any[]) => {};
function WithLog<T extends Ctor>(Base: T) {
    return class extends Base { log = () => {}; };
}
class Plain {}
class C extends WithLog(Plain) {}
function run(c: C) { c.log(); }
function main() { run(new C()); }
