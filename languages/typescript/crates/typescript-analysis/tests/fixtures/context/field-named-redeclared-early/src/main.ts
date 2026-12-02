export {};
function first() {}
function real() {}
class W { write = () => { first(); }; constructor() { this.write(); } }
class E extends W { override write = () => { real(); }; }
function main() { new E(); }
