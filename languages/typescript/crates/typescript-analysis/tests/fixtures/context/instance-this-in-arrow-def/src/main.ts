export {};
function one() {}
function two() {}
class K { flush() { one(); } later() { const go = () => this.flush(); go(); } }
class K2 extends K { flush() { two(); } }
function main() { new K2().later(); }
