export {};
function base() {}
function json() {}
class Writer { write() { base(); } }
class JsonWriter extends Writer { write() { json(); } }
class CsvWriter extends Writer {}
function emit(w: Writer) { w.write(); }
function main() { emit(new JsonWriter()); }
