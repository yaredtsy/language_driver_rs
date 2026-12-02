export {};
function deeper() {}
function base() { deeper(); }
function json() {}
class Writer { write() { base(); } }
class JsonWriter extends Writer { write() { json(); } }
function emit(w: Writer) { w.write(); }
function main() { emit(new JsonWriter()); }
