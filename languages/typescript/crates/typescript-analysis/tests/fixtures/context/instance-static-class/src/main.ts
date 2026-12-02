export {};
interface Writer { write(): void; }
function encode() {}
function csv() {}
class JsonWriter implements Writer { write() { encode(); } }
class CsvWriter implements Writer { write() { csv(); } }
function emit(w: Writer) { w.write(); }
class Holder { json: JsonWriter = new JsonWriter(); go() { emit(this.json); } }
function main(j: JsonWriter) { emit(j); }
