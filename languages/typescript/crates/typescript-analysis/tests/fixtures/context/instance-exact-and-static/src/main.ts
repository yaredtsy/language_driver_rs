export {};
interface Writer { write(): void; }
function encode() {}
function csv() {}
class JsonWriter implements Writer { write() { encode(); } }
class CsvWriter implements Writer { write() { csv(); } }
function emit(w: Writer) { w.write(); }
function main(j: JsonWriter) { emit(new JsonWriter()); emit(j); }
