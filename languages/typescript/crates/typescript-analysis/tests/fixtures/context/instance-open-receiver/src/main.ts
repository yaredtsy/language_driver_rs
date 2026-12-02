export {};
function base() {}
function json() {}
class Writer { write() { base(); } }
class JsonWriter extends Writer { write() { json(); } }
function emit(w: Writer) { w.write(); }
function main(flag: boolean, other: Writer) { emit(flag ? new JsonWriter() : other); }
