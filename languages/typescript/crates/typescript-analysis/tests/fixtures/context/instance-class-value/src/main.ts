export {};
interface Writer { write(): void; }
function encode() {}
function csv() {}
class JsonWriter implements Writer { write() { encode(); } }
class CsvWriter implements Writer { write() { csv(); } }
function emit(w: Writer) { w.write(); }
function build(C: new () => Writer) { const w = new C(); w.write(); }
function main() { build(JsonWriter); }
