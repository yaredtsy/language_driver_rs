export {};
interface Writer { write(): void; }
function encode() {}
function csv() {}
class JsonWriter implements Writer { write() { encode(); } }
class CsvWriter implements Writer { write() { csv(); } }
function emit(w: Writer) { w.write(); }
declare class Ambient implements Writer { write(): void; }
function main() { emit(new Ambient()); }
