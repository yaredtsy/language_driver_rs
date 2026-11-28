export {};
function base() {}
function json() {}
class Writer { write() { base(); } }
class JsonWriter extends Writer { write() { json(); } }
class CsvWriter extends Writer {}
function emit(w: Writer) { w.write(); }
function other() {}
class Other { write() { other(); } }
function main() { emit(new Other()); }
