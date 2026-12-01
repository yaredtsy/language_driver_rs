export {};
function one() {}
function two() {}
class K { flush() { one(); } later() { this.flush(); } }
class K2 extends K { flush() { two(); } }
function main(flag: boolean, k: K) { (flag ? new K2() : k).later(); }
