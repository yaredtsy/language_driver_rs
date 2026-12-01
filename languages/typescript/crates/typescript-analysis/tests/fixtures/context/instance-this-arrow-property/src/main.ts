export {};
function one() {}
function two() {}
class K { flush() { one(); } handler = () => { this.flush(); }; }
class K2 extends K { flush() { two(); } }
function main() { new K2().handler(); }
