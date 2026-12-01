export {};
function a() {}
function b() {}
class Base { write() {} helper() {} }
class A extends Base { write() { this.helper(); } helper() { a(); } }
class B extends Base { write() { this.helper(); } helper() { b(); } }
function emit(w: Base) { w.write(); }
function main(flag: boolean) { emit(flag ? new A() : new B()); }
