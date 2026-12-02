export {};
function save() {}
function main() { const o = { a() { this.b(); }, b() { save(); } }; o.a(); }
