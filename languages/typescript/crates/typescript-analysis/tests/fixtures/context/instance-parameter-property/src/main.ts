export {};
interface Writer { write(): void; }
function encode() {}
function csv() {}
class JsonWriter implements Writer { write() { encode(); } }
class CsvWriter implements Writer { write() { csv(); } }
function emit(w: Writer) { w.write(); }
class Box { constructor(private w: Writer) { this.w = this.w ?? new CsvWriter(); w.write(); } }
function main() { new Box(new JsonWriter()); }
